//! Present a private Win32 desktop through a capture-excluded top-level window.
//! The source desktop is never switched onto the interactive display.
use crate::platform::wide;
use anyhow::{ensure, Context, Result};
use std::{
    mem::{size_of, zeroed},
    ptr,
    sync::{
        atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{IsWindowEnabled, SetFocus};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, StationsAndDesktops::*, Threading::*},
    UI::WindowsAndMessaging::*,
};
#[link(name = "user32")]
extern "system" {
    fn PrintWindow(hwnd: HWND, dc: HDC, flags: u32) -> i32;
}

struct Desktop(isize);
impl Drop for Desktop {
    fn drop(&mut self) {
        unsafe {
            CloseDesktop(self.0);
        }
    }
}
pub struct View {
    pub desktop_name: Vec<u16>,
    shared: Arc<Shared>,
}
struct Shared {
    stop: AtomicBool,
    closed: AtomicBool,
    target: AtomicIsize,
    failure: Mutex<Option<String>>,
    frame: Mutex<Option<Frame>>,
    presenter: AtomicIsize,
    ppt: bool,
    job: Mutex<Option<std::os::windows::io::OwnedHandle>>,
}
struct Frame {
    width: i32,
    height: i32,
    source: HWND,
    pixels: Vec<u8>,
}
impl View {
    pub fn new(title: &str, ppt: bool, id: &str) -> Result<Self> {
        let name = format!("EydAssets-{id}");
        let desktop = unsafe {
            CreateDesktopW(
                wide(&name).as_ptr(),
                ptr::null(),
                ptr::null(),
                0,
                DESKTOP_CREATEWINDOW
                    | DESKTOP_CREATEMENU
                    | DESKTOP_ENUMERATE
                    | DESKTOP_READOBJECTS
                    | DESKTOP_WRITEOBJECTS,
                ptr::null(),
            )
        };
        ensure!(
            desktop != 0,
            "无法创建独立显示桌面：{}",
            std::io::Error::last_os_error()
        );
        let desktop = Arc::new(Desktop(desktop));
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            target: AtomicIsize::new(0),
            failure: Mutex::new(None),
            frame: Mutex::new(None),
            presenter: AtomicIsize::new(0),
            job: Mutex::new(None),
            ppt,
        });
        let (tx, rx) = mpsc::sync_channel(1);
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let state = shared.clone();
        let label = title.to_owned();
        thread::Builder::new()
            .name("protected-window".into())
            .spawn(move || unsafe {
                if let Err(e) = window_thread(state.clone(), label, tx) {
                    *state.failure.lock().unwrap() = Some(format!("{e:#}"));
                }
            })?;
        let input = rx
            .recv_timeout(Duration::from_secs(5))
            .context("受保护显示窗口初始化失败")??;
        let state = shared.clone();
        let result = thread::Builder::new()
            .name("private-desktop-display".into())
            .spawn(move || unsafe {
                let old = GetThreadDesktop(GetCurrentThreadId());
                if SetThreadDesktop(desktop.0) == 0 {
                    let _ = ready_tx.send(Err(anyhow::anyhow!("无法连接独立显示桌面")));
                    return;
                }
                let _ = ready_tx.send(Ok(()));
                if let Err(e) = render(&state, desktop.0, input) {
                    *state.failure.lock().unwrap() = Some(format!("{e:#}"));
                }
                SetThreadDesktop(old);
            });
        let view = Self {
            desktop_name: wide(&format!("WinSta0\\{name}")),
            shared,
        };
        result?;
        ready_rx.recv_timeout(Duration::from_secs(5))??;
        Ok(view)
    }
    pub fn limit_to_job(&self, job: HANDLE) -> Result<()> {
        use std::os::windows::io::FromRawHandle;
        let mut copy = 0;
        unsafe {
            ensure!(
                DuplicateHandle(
                    GetCurrentProcess(),
                    job,
                    GetCurrentProcess(),
                    &mut copy,
                    0,
                    0,
                    DUPLICATE_SAME_ACCESS
                ) != 0,
                "无法关联独立显示桌面"
            );
            *self.shared.job.lock().unwrap() = Some(
                std::os::windows::io::OwnedHandle::from_raw_handle(copy as _),
            );
        }
        Ok(())
    }
    pub fn select(&self, hwnd: HWND) {
        self.shared.target.store(hwnd, SeqCst);
    }
    pub fn closed(&self) -> Result<bool> {
        if let Some(msg) = self.shared.failure.lock().unwrap().as_ref() {
            anyhow::bail!("{msg}")
        }
        Ok(self.shared.closed.load(SeqCst))
    }
}
impl Drop for View {
    fn drop(&mut self) {
        self.shared.stop.store(true, SeqCst);
        let h = self.shared.presenter.load(SeqCst);
        if h != 0 {
            unsafe {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
        }
    }
}
#[derive(Copy, Clone)]
struct Input {
    source: HWND,
    msg: u32,
    w: usize,
    l: isize,
}
struct Ui {
    shared: Arc<Shared>,
    send: mpsc::SyncSender<Input>,
}
fn fit(w: i32, h: i32, fw: i32, fh: i32) -> (i32, i32, i32, i32) {
    let scale = (w as f64 / fw as f64).min(h as f64 / fh as f64);
    let dw = (fw as f64 * scale) as i32;
    let dh = (fh as f64 * scale) as i32;
    ((w - dw) / 2, (h - dh) / 2, dw.max(1), dh.max(1))
}
unsafe extern "system" fn wnd(h: HWND, m: u32, w: usize, l: isize) -> isize {
    if m == WM_NCCREATE {
        SetWindowLongPtrW(
            h,
            GWLP_USERDATA,
            (*(l as *const CREATESTRUCTW)).lpCreateParams as isize,
        );
    }
    let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Ui;
    if p.is_null() {
        return DefWindowProcW(h, m, w, l);
    }
    let ui = &*p;
    match m {
        WM_CLOSE => {
            ui.shared.closed.store(true, SeqCst);
            DestroyWindow(h);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps = zeroed();
            let dc = BeginPaint(h, &mut ps);
            let mut r = zeroed();
            GetClientRect(h, &mut r);
            let saved = SaveDC(dc);
            if let Some(f) = ui.shared.frame.lock().unwrap().as_ref() {
                let (x, y, dw, dh) = fit(r.right, r.bottom, f.width, f.height);
                let info = dib_info(f.width, f.height);
                SetStretchBltMode(dc, COLORONCOLOR);
                StretchDIBits(
                    dc,
                    x,
                    y,
                    dw,
                    dh,
                    0,
                    0,
                    f.width,
                    f.height,
                    f.pixels.as_ptr().cast(),
                    &info,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
                ExcludeClipRect(dc, x, y, x + dw, y + dh);
            }
            FillRect(dc, &r, GetStockObject(BLACK_BRUSH) as _);
            if saved != 0 {
                RestoreDC(dc, saved);
            }
            EndPaint(h, &ps);
            0
        }
        WM_KEYDOWN | WM_KEYUP | WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK
        | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MOUSEWHEEL => {
            let frame = ui.shared.frame.lock().unwrap();
            let Some(f) = frame.as_ref() else { return 0 };
            let mut value = l;
            if (WM_MOUSEFIRST..=WM_MOUSELAST).contains(&m) {
                let mut pt = POINT {
                    x: l as i16 as i32,
                    y: (l >> 16) as i16 as i32,
                };
                if m == WM_MOUSEWHEEL {
                    ScreenToClient(h, &mut pt);
                }
                let mut r = zeroed();
                GetClientRect(h, &mut r);
                let (x, y, dw, dh) = fit(r.right, r.bottom, f.width, f.height);
                if !(x..x + dw).contains(&pt.x) || !(y..y + dh).contains(&pt.y) {
                    return 0;
                }
                value = coords((pt.x - x) * f.width / dw, (pt.y - y) * f.height / dh);
                if m == WM_LBUTTONDOWN {
                    SetFocus(h);
                }
            }
            let _ = ui.send.try_send(Input {
                source: f.source,
                msg: m,
                w,
                l: value,
            });
            0
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}
fn coords(x: i32, y: i32) -> isize {
    ((x as u16 as u32) | ((y as u16 as u32) << 16)) as isize
}
unsafe fn window_thread(
    shared: Arc<Shared>,
    title: String,
    ready: mpsc::SyncSender<Result<mpsc::Receiver<Input>>>,
) -> Result<()> {
    let instance = GetModuleHandleW(ptr::null());
    let class = wide("EncryptAssetsProtectedView");
    let wc = WNDCLASSW {
        style: CS_DBLCLKS,
        lpfnWndProc: Some(wnd),
        hInstance: instance,
        hCursor: LoadCursorW(0, IDC_ARROW),
        lpszClassName: class.as_ptr(),
        ..zeroed()
    };
    if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
        anyhow::bail!("受保护窗口类注册失败")
    }
    let (send, input) = mpsc::sync_channel(256);
    let mut ui = Ui {
        shared: shared.clone(),
        send,
    };
    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    let (style, x, y, w, h) = if shared.ppt {
        (WS_POPUP, 0, 0, sw, sh)
    } else {
        (
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            sw.min(960),
            sh.min(720),
        )
    };
    let hwnd = CreateWindowExW(
        0,
        class.as_ptr(),
        wide(&title).as_ptr(),
        style,
        x,
        y,
        w,
        h,
        0,
        0,
        instance,
        (&mut ui as *mut Ui).cast(),
    );
    ensure!(hwnd != 0, "无法创建受保护窗口");
    let mut affinity = 0;
    if SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) == 0
        || GetWindowDisplayAffinity(hwnd, &mut affinity) == 0
        || affinity != WDA_EXCLUDEFROMCAPTURE
    {
        let _ = ready.send(Err(anyhow::anyhow!("Windows 桌面不支持捕获保护")));
        DestroyWindow(hwnd);
        return Ok(());
    }
    shared.presenter.store(hwnd, SeqCst);
    if ready.send(Ok(input)).is_err() {
        DestroyWindow(hwnd);
        return Ok(());
    }
    let mut msg = zeroed();
    let mut visible = false;
    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
        if msg.hwnd == hwnd && msg.message == WM_APP + 8 {
            if shared.stop.load(SeqCst) {
                break;
            }
            if !visible {
                ShowWindow(hwnd, SW_SHOW);
                SetForegroundWindow(hwnd);
                visible = true;
            }
            InvalidateRect(hwnd, ptr::null(), 0);
        } else {
            // The target program translates forwarded key events on its own message loop.
            if msg.message != WM_KEYDOWN && msg.message != WM_KEYUP {
                TranslateMessage(&msg);
            }
            DispatchMessageW(&msg);
        }
    }
    shared.presenter.store(0, SeqCst);
    if IsWindow(hwnd) != 0 {
        DestroyWindow(hwnd);
    }
    Ok(())
}
fn dib_info(w: i32, h: i32) -> BITMAPINFO {
    unsafe {
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info
    }
}
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *const u8,
    w: i32,
    h: i32,
}
impl Surface {
    unsafe fn new(w: i32, h: i32) -> Result<Self> {
        ensure!(
            w > 0 && h > 0 && i64::from(w) * i64::from(h) <= 33_177_600,
            "窗口尺寸超出显示范围"
        );
        let dc = CreateCompatibleDC(0);
        ensure!(dc != 0, "创建绘图缓冲区失败");
        let mut bits = ptr::null_mut();
        let bitmap = CreateDIBSection(dc, &dib_info(w, h), DIB_RGB_COLORS, &mut bits, 0, 0);
        if bitmap == 0 {
            DeleteDC(dc);
            anyhow::bail!("无法分配窗口图像")
        }
        let old = SelectObject(dc, bitmap);
        Ok(Self {
            dc,
            bitmap,
            old,
            bits: bits.cast(),
            w,
            h,
        })
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
struct Search {
    requested: HWND,
    found: HWND,
    job: HANDLE,
}
unsafe extern "system" fn pick(h: HWND, data: isize) -> i32 {
    let s = &mut *(data as *mut Search);
    if s.requested != 0 && h != s.requested {
        return 1;
    }
    let mut r = zeroed();
    if IsWindowVisible(h) == 0
        || IsIconic(h) != 0
        || GetClientRect(h, &mut r) == 0
        || r.right <= 1
        || r.bottom <= 1
    {
        return 1;
    }
    if s.requested == 0
        && (IsWindowEnabled(h) == 0
            || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE != 0)
    {
        return 1;
    }
    if s.requested == 0 {
        if s.job == 0 {
            return 1;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc == 0 {
            return 1;
        }
        let mut inside = 0;
        let ok = windows_sys::Win32::System::JobObjects::IsProcessInJob(proc, s.job, &mut inside);
        CloseHandle(proc);
        if ok == 0 || inside == 0 {
            return 1;
        }
    }
    s.found = h;
    0
}
unsafe fn forward(event: Input, source: HWND, ppt: bool, focus: &mut HWND) {
    if source != event.source {
        return;
    }
    let mut dst = source;
    let mut l = event.l;
    if (WM_MOUSEFIRST..=WM_MOUSELAST).contains(&event.msg) {
        let mut pt = POINT {
            x: l as i16 as i32,
            y: (l >> 16) as i16 as i32,
        };
        if !ppt {
            loop {
                let child = ChildWindowFromPointEx(
                    dst,
                    pt,
                    CWP_SKIPDISABLED | CWP_SKIPINVISIBLE | CWP_SKIPTRANSPARENT,
                );
                if child == 0 || child == dst {
                    break;
                }
                MapWindowPoints(dst, child, &mut pt, 1);
                dst = child;
            }
        }
        if event.msg == WM_MOUSEWHEEL {
            ClientToScreen(dst, &mut pt);
        }
        if event.msg == WM_LBUTTONDOWN {
            *focus = dst;
        }
        l = coords(pt.x, pt.y);
    } else if !ppt {
        let mut info: GUITHREADINFO = zeroed();
        info.cbSize = size_of::<GUITHREADINFO>() as u32;
        GetGUIThreadInfo(GetWindowThreadProcessId(source, ptr::null_mut()), &mut info);
        if IsChild(source, info.hwndFocus) != 0 {
            dst = info.hwndFocus;
        } else if IsChild(source, *focus) != 0 {
            dst = *focus;
        }
    }
    PostMessageW(dst, event.msg, event.w, l);
}
unsafe fn render(state: &Shared, desktop: isize, input: mpsc::Receiver<Input>) -> Result<()> {
    let mut surface: Option<Surface> = None;
    let mut focus = 0;
    let mut first_failure = None;
    while !state.stop.load(SeqCst) && !state.closed.load(SeqCst) {
        use std::os::windows::io::AsRawHandle;
        let job = state
            .job
            .lock()
            .unwrap()
            .as_ref()
            .map_or(0, |h| h.as_raw_handle() as isize);
        let mut search = Search {
            requested: state.target.load(SeqCst),
            found: 0,
            job,
        };
        if !state.ppt || search.requested != 0 {
            EnumDesktopWindows(desktop, Some(pick), &mut search as *mut _ as isize);
        }
        let h = search.found;
        for event in input.try_iter() {
            if h != 0 {
                forward(event, h, state.ppt, &mut focus);
            }
        }
        let mut rect = zeroed();
        let mut updated = false;
        if h != 0 && GetClientRect(h, &mut rect) != 0 && rect.right > 0 && rect.bottom > 0 {
            if !surface
                .as_ref()
                .is_some_and(|s| s.w == rect.right && s.h == rect.bottom)
            {
                surface = Some(Surface::new(rect.right, rect.bottom)?);
            }
            let s = surface.as_ref().unwrap();
            // PW_CLIENTONLY | PW_RENDERFULLCONTENT is needed for Office's composed slide canvas.
            if PrintWindow(h, s.dc, 3) != 0 {
                updated = true;
                GdiFlush();
                let pixels = std::slice::from_raw_parts(s.bits, s.w as usize * s.h as usize * 4);
                let mut slot = state.frame.lock().unwrap();
                let f = slot.get_or_insert_with(|| Frame {
                    source: h,
                    width: s.w,
                    height: s.h,
                    pixels: Vec::new(),
                });
                f.source = h;
                f.width = s.w;
                f.height = s.h;
                f.pixels.resize(pixels.len(), 0);
                f.pixels.copy_from_slice(pixels);
                drop(slot);
                let window = state.presenter.load(SeqCst);
                if window != 0 {
                    PostMessageW(window, WM_APP + 8, 0, 0);
                }
            }
        }
        if !updated {
            if state.frame.lock().unwrap().take().is_some() {
                let window = state.presenter.load(SeqCst);
                if window != 0 {
                    PostMessageW(window, WM_APP + 8, 0, 0);
                }
            }
            if h != 0 {
                let since = first_failure.get_or_insert_with(Instant::now);
                ensure!(
                    since.elapsed() < Duration::from_secs(3),
                    "此应用未能提供可显示的窗口画面。"
                );
            } else {
                first_failure = None;
            }
        } else {
            first_failure = None;
        }
        thread::sleep(Duration::from_millis(40));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn letterbox_and_pointer_mapping() {
        assert_eq!(fit(1000, 500, 320, 240), (167, 0, 666, 500));
        assert_eq!(fit(320, 240, 320, 180), (0, 30, 320, 180));
        assert_eq!(coords(327, 42), (42 << 16) + 327);
    }
}
