//! Windows Graphics Capture and messages to one Roblox HWND. In particular,
//! no desktop BitBlt, SetForegroundWindow, SendInput or cursor positioning.
use super::{chat_key, client, game_scan, game_window, player_pid, pressed, VK_F3, VK_F7};
use crate::{
    game_window::{Event, Size, Target, Window},
    vision::Frame,
};
use windows::{
    core::{factory, Error, Interface, Result as WinResult},
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{HMODULE, HWND as WinHwnd, RPC_E_CHANGED_MODE},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
            Dxgi::IDXGIDevice,
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
            RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED,
        },
    },
};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    UI::{
        Input::KeyboardAndMouse::{MapVirtualKeyW, MAPVK_VK_TO_VSC_EX},
        WindowsAndMessaging::{
            GetWindowRect, IsIconic, PostMessageW, WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
            WM_LBUTTONUP, WM_MOUSEMOVE,
        },
    },
};

pub(crate) struct BoundWindow {
    hwnd: HWND,
    pid: u32,
    capture: Option<Capture>,
    pixels: Vec<u8>,
}

impl BoundWindow {
    fn post(&self, message: u32, key: usize, param: isize) -> bool {
        if player_pid(self.hwnd) != Some(self.pid) {
            return false;
        }
        let release = matches!(message, WM_LBUTTONUP | WM_KEYUP);
        if !release && unsafe { IsIconic(self.hwnd) } != 0 {
            return false;
        }
        unsafe { PostMessageW(self.hwnd, message, key, param) != 0 }
    }

    fn key(&self, vk: u16, down: bool) -> bool {
        let scan = game_scan(vk)
            .unwrap_or_else(|| unsafe { MapVirtualKeyW(vk.into(), MAPVK_VK_TO_VSC_EX) as u16 });
        if scan == 0 || chat_key(vk, scan) {
            return false;
        }
        let mut flags = 1 | (u32::from(scan & 0xff) << 16);
        if scan >> 8 == 0xe0 {
            flags |= 1 << 24;
        }
        if !down {
            flags |= 3 << 30;
        }
        self.post(
            if down { WM_KEYDOWN } else { WM_KEYUP },
            vk.into(),
            flags as isize,
        )
    }

    fn select_all(&self) -> bool {
        if !self.key(0x11, true) {
            return false;
        }
        let ok = if self.key(0x41, true) {
            let marked = self.post(WM_CHAR, 1, 1);
            self.key(0x41, false) && marked
        } else {
            false
        };
        self.key(0x11, false) && ok
    }
}

impl Window for BoundWindow {
    fn find() -> Result<Target, String> {
        let hwnd = game_window().ok_or("Roblox 창을 찾을 수 없습니다.")?;
        let pid = player_pid(hwnd).ok_or("Roblox 프로세스를 확인할 수 없습니다.")?;
        if unsafe { IsIconic(hwnd) } != 0 {
            return Err("Roblox 창의 최소화를 해제하세요.".into());
        }
        Ok(Target {
            pid,
            id: hwnd as u64,
        })
    }

    fn connect(target: Target) -> Result<Self, String> {
        let bound = Self {
            hwnd: target.id as HWND,
            pid: target.pid,
            capture: None,
            pixels: Vec::new(),
        };
        bound.size().ok_or("Roblox 창이 변경됐습니다.")?;
        Ok(bound)
    }

    fn size(&self) -> Option<Size> {
        if player_pid(self.hwnd) != Some(self.pid) || unsafe { IsIconic(self.hwnd) } != 0 {
            return None;
        }
        let (_, w, h) = client(self.hwnd)?;
        (w * h <= 32 * 1024 * 1024).then_some((w as usize, h as usize))
    }

    fn shortcut(&self) -> bool {
        crate::desktop_ui::shortcuts(pressed(VK_F3), pressed(VK_F7))
    }

    fn emit(&self, event: Event) -> bool {
        match event {
            Event::Move(x, y) | Event::Button(x, y, _) => {
                let (message, flags) = match event {
                    Event::Move(..) => (WM_MOUSEMOVE, 0),
                    Event::Button(_, _, true) => (WM_LBUTTONDOWN, 1),
                    _ => (WM_LBUTTONUP, 0),
                };
                if x > i16::MAX as usize || y > i16::MAX as usize {
                    return false;
                }
                self.post(message, flags, (x | (y << 16)) as isize)
            }
            Event::Key(vk, down) => self.key(vk, down),
            Event::SelectAll => self.select_all(),
            Event::Type(ch) => ch
                .encode_utf16(&mut [0; 2])
                .iter()
                .all(|v| self.post(WM_CHAR, (*v).into(), 1)),
        }
    }

    fn frame(&mut self, size: Size) -> Result<Option<Frame<'_>>, String> {
        if self.size() != Some(size) {
            return Err("Roblox 창이 변경됐습니다.".into());
        }
        if self.capture.as_ref().is_none_or(|c| c.client_size != size) {
            self.capture = None;
            self.capture =
                Some(Capture::open(self.hwnd, size).map_err(|e| {
                    format!("Windows에서 Roblox 창 캡처를 시작할 수 없습니다. {e}")
                })?);
        }
        let capture = self.capture.as_mut().unwrap();
        match capture
            .read(self.hwnd, &mut self.pixels)
            .map_err(|e| format!("Roblox 창 캡처에 실패했습니다. {e}"))?
        {
            Read::Pending => return Ok(None),
            Read::Resize => {
                self.capture = None;
                return Ok(None);
            }
            Read::Ready => {}
        }
        if self.size() != Some(size) {
            return Err("Roblox 창이 변경됐습니다.".into());
        }
        Frame::new(&self.pixels, size.0, size.1, size.0 * 4, 4, true)
            .map(Some)
            .ok_or_else(|| "Roblox 창을 읽지 못했습니다.".into())
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

struct Capture {
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    context: ID3D11DeviceContext,
    staging: ID3D11Texture2D,
    client_size: Size,
    outer_size: SizeInt32,
    // Drop the WinRT objects before leaving the apartment.
    _apartment: Option<Apartment>,
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

enum Read {
    Pending,
    Resize,
    Ready,
}

impl Capture {
    fn open(hwnd: HWND, size: Size) -> WinResult<Self> {
        let apartment = match unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
            Ok(()) => Some(Apartment),
            Err(e) if e.code() == RPC_E_CHANGED_MODE => None,
            Err(e) => return Err(e),
        };
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(WinHwnd(hwnd))? };
        let outer_size = item.Size()?;
        let (mut device, mut context) = (None, None);
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let device = device.ok_or_else(Error::empty)?;
        let context = context.ok_or_else(Error::empty)?;
        let dxgi = device.cast::<IDXGIDevice>()?;
        let direct =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast::<IDirect3DDevice>()?;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size.0 as u32,
            Height: size.1 as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let mut staging = None;
        unsafe {
            device.CreateTexture2D(&desc, None, Some(&mut staging))?;
        }
        let staging = staging.ok_or_else(Error::empty)?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &direct,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            outer_size,
        )?;
        let session = pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsCursorCaptureEnabled(false);
        session.StartCapture()?;
        Ok(Self {
            session,
            pool,
            context,
            staging,
            client_size: size,
            outer_size,
            _apartment: apartment,
        })
    }

    fn read(&self, hwnd: HWND, pixels: &mut Vec<u8>) -> WinResult<Read> {
        // Poll the free-threaded pool without requiring a UI dispatcher. A
        // successful call with a null frame maps to Error::empty in windows-core.
        let mut frame = None;
        for _ in 0..2 {
            match self.pool.TryGetNextFrame() {
                Ok(f) => {
                    if let Some(old) = frame.replace(f) {
                        old.Close()?;
                    }
                }
                Err(e) if e.code() == Error::empty().code() => break,
                Err(e) => return Err(e),
            }
        }
        let Some(frame) = frame else {
            return Ok(Read::Pending);
        };
        let bounds = frame.ContentSize()?;
        if bounds != self.outer_size {
            frame.Close()?;
            return Ok(Read::Resize);
        }
        let Some(region) = client_region(hwnd, bounds, self.client_size) else {
            frame.Close()?;
            return Ok(Read::Pending);
        };
        let access = frame.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?;
        let texture: ID3D11Texture2D = unsafe { access.GetInterface()? };
        let (w, h) = self.client_size;
        pixels.resize(w * h * 4, 0);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            self.context.CopySubresourceRegion(
                &self.staging,
                0,
                0,
                0,
                0,
                &texture,
                0,
                Some(&region),
            );
            self.context
                .Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            // The staging resource is BGRA with row padding managed by D3D.
            for (y, row) in pixels.chunks_exact_mut(w * 4).enumerate() {
                let src = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
                std::ptr::copy_nonoverlapping(src, row.as_mut_ptr(), row.len());
            }
            self.context.Unmap(&self.staging, 0);
        }
        frame.Close()?;
        Ok(Read::Ready)
    }
}

// WGC includes the title bar. Clicks and recognition use client coordinates.
// Accept only a window rectangle whose size actually matches the frame.
fn client_region(hwnd: HWND, outer: SizeInt32, size: Size) -> Option<D3D11_BOX> {
    let (origin, width, height) = client(hwnd)?;
    if size != (width as usize, height as usize) {
        return None;
    }
    let mut rect = RECT::default();
    let matches = |r: &RECT| (r.right - r.left, r.bottom - r.top) == (outer.Width, outer.Height);
    let dwm = unsafe {
        DwmGetWindowAttribute(
            WinHwnd(hwnd),
            DWMWA_EXTENDED_FRAME_BOUNDS,
            std::ptr::addr_of_mut!(rect).cast(),
            std::mem::size_of::<RECT>() as u32,
        )
    };
    if (dwm.is_err() || !matches(&rect))
        && (unsafe { GetWindowRect(hwnd, &mut rect) } == 0 || !matches(&rect))
    {
        return None;
    }
    let x = origin.x - rect.left;
    let y = origin.y - rect.top;
    if x < 0 || y < 0 || x + width > outer.Width || y + height > outer.Height {
        return None;
    }
    Some(D3D11_BOX {
        left: x as u32,
        top: y as u32,
        front: 0,
        right: (x + width) as u32,
        bottom: (y + height) as u32,
        back: 1,
    })
}
