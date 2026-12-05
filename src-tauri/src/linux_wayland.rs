//! Capture the selected native Hyprland surface, including when another window overlaps it.
use rustix::{
    event::{poll, PollFd, PollFlags},
    fs::{memfd_create, MemfdFlags},
};
use std::{
    fs::File,
    io::Read,
    os::fd::AsFd,
    time::{Duration, Instant},
};
use wayland_client::{
    delegate_noop,
    globals::{registry_queue_init, GlobalListContents},
    protocol::{wl_buffer, wl_registry, wl_shm, wl_shm_pool},
    Connection, Dispatch, QueueHandle, WEnum,
};
use wayland_protocols_hyprland::toplevel_export::v1::client::{
    hyprland_toplevel_export_frame_v1 as export,
    hyprland_toplevel_export_manager_v1::HyprlandToplevelExportManagerV1 as Manager,
};

#[derive(Default)]
struct Capture {
    layout: Option<(wl_shm::Format, u32, u32, u32)>,
    formats_done: bool,
    inverted: bool,
    ready: bool,
    failed: bool,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Capture {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(Capture: ignore Manager);
delegate_noop!(Capture: ignore wl_shm::WlShm);
delegate_noop!(Capture: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Capture: ignore wl_buffer::WlBuffer);

impl Dispatch<export::HyprlandToplevelExportFrameV1, ()> for Capture {
    fn event(
        state: &mut Self,
        _: &export::HyprlandToplevelExportFrameV1,
        event: export::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            export::Event::Buffer {
                format: WEnum::Value(format),
                width,
                height,
                stride,
            } => {
                state.layout = Some((format, width, height, stride));
            }
            export::Event::BufferDone => state.formats_done = true,
            export::Event::Flags {
                flags: WEnum::Value(flags),
            } => {
                state.inverted = flags.contains(export::Flags::YInvert);
            }
            export::Event::Ready { .. } => state.ready = true,
            export::Event::Failed => state.failed = true,
            _ => {}
        }
    }
}

pub(super) fn capture(handle: u32) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let conn = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<Capture>(&conn)?;
    let qh = queue.handle();
    let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ())?;
    let manager: Manager = globals.bind(&qh, 2..=2, ())?;
    let frame = manager.capture_toplevel(0, handle, &qh, ());
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut state = Capture::default();
    let mut copy = None;
    while !state.ready {
        queue.dispatch_pending(&mut state)?;
        if state.failed {
            return Err("게임 창 프레임 요청이 거절됐습니다.".into());
        }
        if state.ready {
            break;
        }
        if state.formats_done && copy.is_none() {
            let (format, w, h, stride) = state
                .layout
                .ok_or("공유 메모리 캡처를 지원하지 않습니다.")?;
            let size = stride
                .checked_mul(h)
                .filter(|n| *n <= 128 * 1024 * 1024)
                .ok_or("게임 화면 크기 오류")?;
            if w == 0 || h == 0 || w.checked_mul(4).is_none_or(|n| n > stride) {
                return Err("게임 화면 형식 오류".into());
            }
            let file = File::from(memfd_create("acrux-sober-frame", MemfdFlags::CLOEXEC)?);
            file.set_len(u64::from(size))?;
            let pool = shm.create_pool(file.as_fd(), size as i32, &qh, ());
            let buffer = pool.create_buffer(0, w as i32, h as i32, stride as i32, format, &qh, ());
            pool.destroy();
            frame.copy(&buffer, 1);
            copy = Some((file, buffer));
        }
        queue.flush()?;
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .ok_or("게임 창 캡처 시간 초과")?
            .try_into()?;
        if let Some(reader) = queue.prepare_read() {
            if poll(&mut [PollFd::new(&conn, PollFlags::IN)], Some(&remaining))? == 0 {
                return Err("게임 창 캡처 시간 초과".into());
            }
            reader.read()?;
        }
    }
    let (mut file, buffer) = copy.ok_or("게임 화면 버퍼가 없습니다.")?;
    frame.destroy();
    buffer.destroy();
    let (format, w, h, stride) = state.layout.ok_or("게임 화면 형식 오류")?;
    let mut bytes = vec![0; stride as usize * h as usize];
    file.read_exact(&mut bytes)?;
    rgba(
        &bytes,
        format,
        (w as usize, h as usize, stride as usize),
        state.inverted,
    )
    .map_err(Into::into)
}

fn rgba(
    bytes: &[u8],
    format: wl_shm::Format,
    (width, height, stride): (usize, usize, usize),
    inverted: bool,
) -> Result<Vec<u8>, &'static str> {
    use wl_shm::Format::*;
    let bgr = match format {
        Xrgb8888 | Argb8888 => true,
        Xbgr8888 | Abgr8888 => false,
        _ => return Err("게임 창의 픽셀 형식을 지원하지 않습니다."),
    };
    let mut result = Vec::with_capacity(8 + width * height * 4);
    result.extend_from_slice(&(width as u32).to_le_bytes());
    result.extend_from_slice(&(height as u32).to_le_bytes());
    for y in 0..height {
        let offset = if inverted { height - 1 - y } else { y } * stride;
        for pixel in bytes[offset..offset + width * 4].chunks_exact(4) {
            let rgb = if bgr {
                [pixel[2], pixel[1], pixel[0], 255]
            } else {
                [pixel[0], pixel[1], pixel[2], 255]
            };
            result.extend_from_slice(&rgb);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capture_keeps_physical_pixels_and_honors_row_padding_and_inversion() {
        let bytes = [
            1, 2, 3, 0, 4, 5, 6, 0, 0, 0, 0, 0, 7, 8, 9, 0, 10, 11, 12, 0, 0, 0, 0, 0,
        ];
        let data = rgba(&bytes, wl_shm::Format::Xrgb8888, (2, 2, 12), true).unwrap();
        let frame = crate::vision::Frame::from_snapshot(&data).unwrap();
        assert_eq!((frame.width, frame.height), (2, 2));
        assert_eq!(frame.pixel(0, 0), [9, 8, 7]);
        assert_eq!(frame.pixel(1, 1), [6, 5, 4]);
    }
}
