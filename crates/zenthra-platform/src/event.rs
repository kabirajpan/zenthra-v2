use winit::event::{ElementState, MouseButton, TouchPhase};
pub use winit::keyboard::KeyCode;

#[derive(Debug, Clone)]
pub enum PlatformEvent {
    MouseMoved {
        x: f64,
        y: f64,
    },
    MouseButton {
        button: MouseButton,
        state: ElementState,
    },
    MouseWheel {
        delta_x: f32,
        delta_y: f32,
    },
    TouchScroll {
        delta_x: f32,
        delta_y: f32,
    },
    KeyDown {
        key: KeyCode,
    },
    KeyUp {
        key: KeyCode,
    },
    CharTyped(char),
    ImePreedit(String),
    Touch {
        id: u64,
        phase: TouchPhase,
        x: f64,
        y: f64,
    },
    Tap {
        x: f64,
        y: f64,
    },
    PinchZoom {
        scale: f32,
        center_x: f32,
        center_y: f32,
    },
    PinchPan {
        delta_x: f32,
        delta_y: f32,
        center_x: f32,
        center_y: f32,
    },
    PinchRotate {
        delta_rad: f32,
        center_x: f32,
        center_y: f32,
    },
    Focused(bool),
    Occluded(bool),
    InsetsChanged {
        top: f32,
        right: f32,
        bottom: f32,
        left: f32,
    },
}
