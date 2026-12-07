# Zenthra on Android: Architecture, Capabilities & Polishing Roadmap

This document outlines the technical specification, current state, and the comprehensive engineering roadmap required to make **Zenthra** a tier-1, production-ready, polished UI framework on **Android**.

---

## 1. Executive Summary & Why Zenthra Fits Mobile

Unlike traditional desktop GUI libraries (or legacy C immediate-mode libraries like `leif`/`reif`), Zenthra is uniquely positioned to thrive on Android:

* **GPU Architecture (`wgpu`)**: Native compilation to **Vulkan** (and OpenGL ES 3.0 fallback) without rewriting shaders or maintaining legacy GL pipelines.
* **Modern Toolchain (Rust + NDK)**: Zero-cost FFI, memory safety, and seamless multi-ABI packaging (`aarch64-linux-android`) via `cargo-ndk`.
* **Cosmic Typography**: Built on `cosmic-text` with HarfBuzz shaping and FreeType/fontconfig fallback, capable of scaling from desktop HiDPI to mobile Retina screens.
* **Modern Visual Pipeline**: In-engine Kawase dual-pass blur, frosted glassmorphism, and custom WGSL fragment shaders, running at 60Hz/120Hz display refresh rates.

However, moving from desktop (mouse/keyboard, constant power, fixed window) to mobile (capacitive touch, battery constraints, soft keyboards, dynamic surfaces) requires dedicated subsystems.

---

## 2. Current State in Zenthra v2

A baseline foundation for Android is already present in the workspace:

1. **Platform Crate (`zenthra-platform`)**:
   - `android-activity = "0.6"` with `native-activity` declared in `Cargo.toml`.
   - Initial touch event handling in `app.rs` (`WindowEvent::Touch` mapping to `PlatformEvent::Touch`).
   - Rudimentary touch-slop threshold (`total_dist > 8.0`) to differentiate taps from dragging.
2. **Typography (`zenthra-text`)**:
   - Android font loading hook loading `/system/fonts/Roboto-Regular.ttf` and `/system/fonts/`.
3. **Packaging Metadata (`crates/zenthra/Cargo.toml`)**:
   - `[package.metadata.android]` targeting `min_sdk_version = 21`, `target_sdk_version = 33`, and `aarch64-linux-android`.

---

## 3. The Polishing Roadmap: What Needs Improvement

To reach native, buttery-smooth mobile polish, the following 6 core pillars must be engineered:

```
┌────────────────────────────────────────────────────────────────────────┐
│                        ZENTHRA ANDROID ENGINE                          │
├───────────────────┬───────────────────┬────────────────────────────────┤
│ 1. Touch & Fling  │ 2. Soft Keyboard  │ 3. Surface & Power Lifecycle   │
│ • Kinetic scroll  │ • JNI Input bridge│ • WGPU Surface re-creation     │
│ • Multi-touch     │ • IME insets pan  │ • Zero-drain static idle loop  │
│ • Density slop    │ • Text composition│ • Configuration & rotation     │
├───────────────────┼───────────────────┼────────────────────────────────┤
│ 4. DPI & Hitboxes │ 5. System Services│ 6. Typography & Emojis         │
│ • Logical DP unit │ • Android clipboard│ • /system/etc/fonts.xml parse  │
│ • 48dp touch box  │ • Back button nav │ • NotoColorEmoji glyph caching │
│ • Screen scale fac│ • Safe area insets│ • System dark/light theme sync │
└───────────────────┴───────────────────┴────────────────────────────────┘
```

---

### Pillar 1: Touch Interaction, Gestures & Kinetic Physics

#### The Problem
Currently, touch movement synthesizes discrete `PlatformEvent::MouseWheel` events when movement exceeds 8 pixels. On a phone:
- 8 raw pixels on a 480 DPI screen is less than 0.4mm, causing accidental scroll locks during taps.
- Releasing a finger abruptly stops the scroll with zero momentum. Mobile users expect fluid, inertial decay (fling physics).

#### Implementation Blueprint

##### A. Density-Scaled Touch Slop
Touch slop must scale with display density (`scale_factor`):
$$\text{TouchSlop}_{\text{px}} = 8.0 \times \text{scale\_factor}$$

##### B. Fling & Momentum Model
Store the last $N$ touch positions and timestamps in a circular buffer (e.g., 100ms sample window). On `TouchPhase::Ended`, compute release velocity $v_0$ (px/sec). Feed into an exponential decay curve:

$$v(t) = v_0 \cdot e^{-\gamma \cdot t}$$
$$\Delta s = \int_{0}^{\Delta t} v(t) \, dt$$

Where $\gamma \approx 3.2$ is the friction coefficient. When $|v(t)| < 10.0\text{ px/sec}$, snap to rest and switch back to `RenderMode::Static`.

##### C. Multi-Touch Gesture Router
Replace the single `active_touch_id: Option<u64>` with a multi-touch pointer tracker:
```rust
pub struct TouchTracker {
    pub pointers: HashMap<u64, TouchPoint>,
    pub gesture_state: GestureState, // None, Tap, Scroll, PinchZoom
}
```
* **Single finger**: Tap, Long-Press, Drag, Kinetic Scroll.
* **Two fingers**: Compute pinch-to-zoom ratio ($d_1 / d_0$) and mid-point pan for canvases and media viewports.

##### D. 48dp Minimum Interactive Hitboxes
Mobile touch requires a minimum accessible target of **$48 \times 48\text{ dp}$**. 
Extend `zenthra-widgets` so small toggles, checkboxes, and icons expand their touch hitboxes internally without expanding their visual bounds.

---

### Pillar 2: Soft Keyboard (IME) & Viewport Insets

#### The Problem
Android does not have physical keys. Tapping an `Input` or `TextArea` currently does nothing because `InputMethodManager` is not notified, and there is no handling for the on-screen keyboard covering the UI.

#### Implementation Blueprint

##### A. JNI Virtual Keyboard Controller
Create a platform bridge in `zenthra-platform` using `android-activity`:
```rust
pub fn show_soft_input(app: &AndroidApp) {
    app.show_soft_input(true);
}

pub fn hide_soft_input(app: &AndroidApp) {
    app.hide_soft_input(true);
}
```
* Trigger `show_soft_input` whenever a text field gains focus (`active_id == id`).
* Trigger `hide_soft_input` on outside touch, Enter/Done action, or Back button press.

##### B. Keyboard Insets & Auto-Scroll
When the virtual keyboard slides up:
1. `winit` / `android-activity` receives window inset changes (`WindowInsetsCompat.Type.ime()`).
2. Zenthra must subtract the keyboard height from the available viewport height:
   $$\text{AvailableHeight} = \text{ScreenHeight} - \text{KeyboardHeight} - \text{SystemBarInsets}$$
3. The focused input container must automatically calculate its vertical position and smoothly scroll itself into the visible portion of the viewport.

---

### Pillar 3: Surface Lifecycle & Zero-Drain Power Management

#### The Problem
On Android, when an app is backgrounded or the screen is turned off:
- The OS **destroys the underlying `ANativeWindow` surface**.
- If a render loop attempts to present to a destroyed surface, the app panics or triggers a Vulkan surface lost error (`VK_ERROR_SURFACE_LOST_KHR`).
- Running a continuous render loop on battery drains the device and causes thermal throttling.

#### Implementation Blueprint

##### A. Resilient Surface Lifecycle
In `zenthra-platform/src/app.rs`:
```rust
match event {
    Event::Resumed => {
        // Android created a new ANativeWindow: recreate wgpu Surface and swapchain
        self.recreate_surface();
        self.request_redraw();
    }
    Event::Suspended => {
        // Android destroyed the ANativeWindow: drop wgpu Surface immediately
        self.drop_surface();
    }
}
```
* Safely unbind the surface during `Suspended` to allow Android to reclaim VRAM without killing the process.
* Restore textures and pipelines cleanly on `Resumed`.

##### B. Strict Event-Driven Idle (`RenderMode::Static`)
* On desktop, idling at 0% CPU is good practice; on mobile, **it is mandatory**.
* Zenthra’s `RenderMode::Static` must use `ControlFlow::Wait` whenever there are no active animations, inertia flings, or blinking cursors.

---

### Pillar 4: Display Density (DP vs PX) & Edge-to-Edge Safe Areas

#### The Problem
* Desktop UI often assumes 1 point = 1 pixel (or 1.25x/1.5x display scaling).
* Modern Android devices feature pixel densities between **2.0x (xhdpi)** and **4.0x (xxxhdpi)**. A button defined as `height(40.0)` in raw pixels is rendered as a razor-thin 10dp strip on a flagship phone.
* Modern screens feature display cutouts (camera notches, dynamic islands, pill cutouts) and gesture navigation bars.

#### Implementation Blueprint

##### A. The `dp` Sizing Standard
Integrate density scaling directly into the layout and font calculators:
$$\text{Pixels} = \text{Points}_{\text{dp}} \times \text{Window::scale\_factor}()$$
* Ensure all styling macros (`padding`, `radius`, `width`, `height`, `gap`) operate in logical density-independent units.
* The renderer translates to physical pixels only at the final instance-generation stage before uploading to `wgpu`.

##### B. Safe Area Insets (Edge-to-Edge Support)
Capture system window insets:
* Top: Status bar + camera cutout notch.
* Bottom: Gesture navigation bar pill.
* Expose safe-area padding helpers:
  ```rust
  ui.container()
      .safe_area_padding() // Automatically applies top and bottom padding based on device cutouts
      .show(|ui| { ... });
  ```

---

### Pillar 5: Android Clipboard & System Navigation

#### The Problem
`crates/zenthra-widgets/src/input.rs` previously had `#[cfg(not(target_os = "android"))]` surrounding clipboard read/writes because `arboard` does not support Android natively.

#### Implementation Blueprint

##### A. Native Android Clipboard Service
Implement a clean JNI clipboard backend in `zenthra-platform`:
* Read: Access `ClipData` from `android.content.ClipboardManager` to support paste actions in `Input` and `TextArea`.
* Write: Set plain text to `ClipboardManager` on copy/cut.

##### B. System Back Button / Predictive Back Navigation
* Listen for Android's back gesture / physical back key (`KeyCode::Escape` or `KeyEvent::Back`).
* Route back events hierarchically:
  1. Dismiss active dropdowns, context menus, or modals (`ui.overlay`).
  2. Clear focus from active text fields and dismiss the soft keyboard.
  3. Pop navigational history or exit the application.

---

### Pillar 6: Complete Typography & Mobile Font Stack

#### The Problem
Android does not bundle a single monolithic desktop font. Instead, it maintains a system XML font map (`/system/etc/fonts.xml`) referencing:
- `Roboto-Regular.ttf`, `Roboto-Medium.ttf`, `Roboto-Bold.ttf`
- `NotoColorEmoji.ttf` (Color CBDT/CBLC or COLR/CPAL emojis)
- Language-specific fallback fonts (`NotoSansCJK`, `NotoSansDevanagari`, `NotoSansArabic`, etc.)

#### Implementation Blueprint
1. In `zenthra-text/src/defaults/cosmic_font.rs`:
   * Parse `/system/etc/fonts.xml` at startup to register all family variants (weights, styles) into `cosmic-text`'s `FontSystem`.
   * Ensure `NotoColorEmoji.ttf` is explicitly registered in the fallback chain so emojis render with native vibrant color glyphs rather than missing font boxes.

---

## 4. Phase-by-Phase Execution Plan

| Phase | Milestone | Deliverables | Status |
| :--- | :--- | :--- | :--- |
| **Phase 1** | **Touch & Scroll Physics** | Density-scaled touch slop, kinetic fling deceleration curve, touch interruption, tap disambiguation. | ✅ **Implemented** |
| **Phase 2** | **Surface & Lifecycle Stability** | Resilient `wgpu` surface lifecycle with `suspended()` / `resumed()` handling, zero-drain idle loop. | ✅ **Implemented** |
| **Phase 3** | **Soft Input & Keyboard** | `SetImeAllowed` window action, `ui.show/hide_soft_keyboard()`, auto focus/dismiss on enter & outside click. | ✅ **Implemented** |
| **Phase 4** | **Platform Services & Polish** | Android clipboard support, back-gesture routing (`ui.back_pressed()`), safe-area padding, 44dp touch targets, Android emoji font loading. | ✅ **Implemented** |

---

## 5. Building & Running Zenthra on Android

### Prerequisites
```bash
# 1. Install Rust Android compilation targets
rustup target add aarch64-linux-android

# 2. Install cargo-ndk
cargo install cargo-ndk

# 3. Ensure ANDROID_HOME and ANDROID_NDK_HOME are exported
export ANDROID_HOME=$HOME/Android/Sdk
export ANDROID_NDK_HOME=$ANDROID_HOME/ndk/<installed-ndk-version>
```

### Build Command
```bash
cargo ndk -t aarch64-linux-android -o ./android_app/app/src/main/jniLibs build --package zenthra --release
```

---

## 6. Summary: The Vision

With these 6 pillars implemented, Zenthra will be one of the few frameworks in the world offering:
1. **100% Rust memory safety** across the entire UI stack.
2. **GPU-driven glassmorphism and custom shaders** on both mobile and desktop.
3. **Reactive ergonomics** without sacrificing immediate-mode simplicity.
4. **Seamless cross-platform sharing** with native Rust engines (like AfterMotion's `aftermotion-core-v2`).

