//! Describes the capabilities of the currently running macOS bundle.
#[derive(Clone, Copy, serde::Serialize)]
pub(crate) struct Access {
    pub capture: bool,
    pub input: bool,
}

impl Access {
    pub fn from_mask(mask: u32) -> Self {
        Self {
            capture: mask & 1 != 0,
            input: mask & 2 != 0,
        }
    }

    pub fn require_route_input(self) -> Result<(), &'static str> {
        if self.input {
            Ok(())
        } else {
            Err("macOS 권한 확인 · 현재 실행 중인 Acrux에 손쉬운 사용 권한이 필요합니다.")
        }
    }

    pub fn require(self, needs_input: bool) -> Result<(), &'static str> {
        match (self.capture, !needs_input || self.input) {
            (true, true) => Ok(()),
            (false, true) => Err("macOS 권한 확인 · 현재 실행 중인 Acrux에 화면 기록 권한이 필요합니다."),
            (true, false) => Err("macOS 권한 확인 · 현재 실행 중인 Acrux에 손쉬운 사용 권한이 필요합니다."),
            (false, false) => Err("macOS 권한 확인 · 현재 실행 중인 Acrux에 화면 기록과 손쉬운 사용 권한이 필요합니다."),
        }
    }
}

#[test]
fn preview_only_needs_capture_while_automatic_input_needs_both_permissions() {
    for mask in 0..4 {
        let access = Access::from_mask(mask);
        assert_eq!(access.require_route_input().is_ok(), mask & 2 != 0);
        assert_eq!(access.require(false).is_ok(), mask & 1 != 0);
        assert_eq!(access.require(true).is_ok(), mask == 3);
    }
    let camera = Access::from_mask(2).require(true).unwrap_err();
    assert!(camera.contains("화면 기록") && !camera.contains("손쉬운 사용"));
    let input = Access::from_mask(1).require(true).unwrap_err();
    assert!(input.contains("손쉬운 사용") && !input.contains("화면 기록"));
}
