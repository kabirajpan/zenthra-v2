pub mod app;

// Re-export everything the user needs
pub use app::{App, CustomRenderContext, CustomRenderHook};
pub use zenthra_core::{
    style, Align, BackdropFilter, Background, Border, BorderAlignment, BoxStyle, Color, ColorStop,
    Direction, EdgeInsets, Event, Filter, Gradient, GradientDirection, Id, ImageSource, IntoAnchor,
    IntoMeshPoints, IntoStops, ObjectFit, Placement, Point, PopoverAlign, Rect, RenderMode,
    Response, Role, Size, Styleable,
};
pub use zenthra_platform as platform;
pub use zenthra_platform::app::WindowAction;
pub use zenthra_platform::event::{KeyCode, PlatformEvent};
pub use zenthra_state as state;
pub use zenthra_state::{
    batch, clear_context, has_context, on_state_change, provide_context, remove_context,
    use_context, ArcSignal, Computed, Effect, Signal, Store,
};
pub use zenthra_widgets::container::{Direction as LayoutDirection, Wrap};
pub use zenthra_widgets::text::{CursorIcon, FontStyle, FontWeight, TextWrap};
pub use zenthra_widgets::ui::register_system_clipboard_hooks;
pub use zenthra_widgets::{
    icons, Animation, ButtonBuilder, CardBuilder, CheckboxBuilder, ContainerBuilder, Cursor,
    DragValueBuilder, DropdownBuilder, FloatingWindowBuilder, ImageBuilder, InputBuilder,
    IntoDecoration, IntoStateProps, MenuBarBuilder, MenuBuilder, MenuItemBuilder, NumericValue,
    PanelBuilder, PopoverBuilder, ProgressBarBuilder, RadioBuilder, SliderBuilder, SplitterBuilder,
    StackBuilder, StateProp, Style, Text, TextAreaBuilder, TextBuilder, TextDecoration,
    ToggleBuilder, Tooltip, Transform, Ui,
};

pub mod prelude {
    pub use crate::App;
    pub use zenthra_core::{
        style, Align, BackdropFilter, Background, Border, BorderAlignment, BoxStyle, Color,
        ColorStop, Direction, EdgeInsets, Filter, Gradient, GradientDirection, ImageSource,
        IntoAnchor, IntoMeshPoints, IntoStops, ObjectFit, Placement, PopoverAlign, RenderMode,
        Response, Role, Styleable,
    };
    pub use zenthra_platform as platform;
    pub use zenthra_platform::app::WindowAction;
    pub use zenthra_platform::event::{KeyCode, PlatformEvent};
    pub use zenthra_state::{
        batch, clear_context, has_context, provide_context, remove_context, use_context, ArcSignal,
        Computed, Effect, Signal, Store,
    };
    pub use zenthra_widgets::container::{Direction as LayoutDirection, Wrap};
    pub use zenthra_widgets::text::{CursorIcon, FontStyle, FontWeight, TextWrap};
pub use zenthra_widgets::ui::register_system_clipboard_hooks;
    pub use zenthra_widgets::{
        icons, Animation, AnimationConfig, AnimationCurve, AnimationLoop, ButtonBuilder,
        CardBuilder, CheckboxBuilder, ContainerBuilder, Cursor, DragValueBuilder, DropdownBuilder,
        FloatingWindowBuilder, ImageBuilder, InputBuilder, IntoDecoration, IntoStateProps,
        MenuBarBuilder, MenuBuilder, MenuItemBuilder, NumericValue, PanelBuilder, PopoverBuilder,
        ProgressBarBuilder, RadioBuilder, SliderBuilder, SplitterBuilder, StackBuilder, StateProp,
        Style, Text, TextAreaBuilder, TextBuilder, TextDecoration, ToggleBuilder, Tooltip,
        Transform, Ui,
    };
}
