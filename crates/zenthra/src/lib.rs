pub mod app;

// Re-export everything the user needs
pub use app::{App, CustomRenderContext, CustomRenderHook};
pub use zenthra_core::{
    Color, EdgeInsets, Event, Id, Point, Rect, RenderMode, Response, Role, Size, Align, Border, BorderAlignment,
    BoxStyle, Styleable, ImageSource, ObjectFit, BackdropFilter, Filter, style, Placement, PopoverAlign, GradientDirection,
    Gradient, Background, ColorStop, Direction, IntoStops, IntoAnchor, IntoMeshPoints,
};
pub use zenthra_widgets::container::{Direction as LayoutDirection, Wrap};
pub use zenthra_widgets::text::{FontWeight, CursorIcon, TextWrap, FontStyle};
pub use zenthra_widgets::{
    Ui, ButtonBuilder, ContainerBuilder, InputBuilder, SliderBuilder, TextBuilder,
    TextAreaBuilder, FloatingWindowBuilder, ImageBuilder, CardBuilder, PanelBuilder,
    StackBuilder, SplitterBuilder, ProgressBarBuilder, CheckboxBuilder, ToggleBuilder, RadioBuilder, DropdownBuilder,
    MenuBarBuilder, MenuBuilder, MenuItemBuilder, PopoverBuilder, DragValueBuilder, NumericValue, icons,
    TextDecoration, IntoDecoration, StateProp, Style, Text, Transform, Cursor, Tooltip, Animation,
    IntoStateProps,
};
pub use zenthra_platform::app::WindowAction;
pub use zenthra_platform::event::{PlatformEvent, KeyCode};
pub use zenthra_platform as platform;
pub use zenthra_state::{
    ArcSignal, Computed, Effect, Signal, Store, batch, clear_context, has_context, on_state_change,
    provide_context, remove_context, use_context,
};
pub use zenthra_state as state;

pub mod prelude {
    pub use crate::App;
    pub use zenthra_core::{
        Color, EdgeInsets, RenderMode, Response, Role, Align, Border, BorderAlignment, BoxStyle, Styleable,
        ImageSource, ObjectFit, BackdropFilter, Filter, style, Placement, PopoverAlign, GradientDirection,
        Gradient, Background, ColorStop, Direction, IntoStops, IntoAnchor, IntoMeshPoints,
    };
    pub use zenthra_widgets::container::{Direction as LayoutDirection, Wrap};
    pub use zenthra_widgets::text::{FontWeight, CursorIcon, TextWrap, FontStyle};
    pub use zenthra_widgets::{
        Ui, ButtonBuilder, ContainerBuilder, InputBuilder, SliderBuilder, TextBuilder,
        TextAreaBuilder, FloatingWindowBuilder, ImageBuilder, CardBuilder, PanelBuilder,
        StackBuilder, SplitterBuilder, ProgressBarBuilder, CheckboxBuilder, ToggleBuilder, RadioBuilder, DropdownBuilder,
        MenuBarBuilder, MenuBuilder, MenuItemBuilder, PopoverBuilder, DragValueBuilder, NumericValue, icons,
        TextDecoration, IntoDecoration, StateProp, Style, Text, Transform, Cursor, Tooltip, Animation,
        IntoStateProps, AnimationCurve, AnimationLoop, AnimationConfig,
    };
    pub use zenthra_platform::app::WindowAction;
    pub use zenthra_platform::event::{PlatformEvent, KeyCode};
    pub use zenthra_platform as platform;
    pub use zenthra_state::{
        ArcSignal, Computed, Effect, Signal, Store, batch, clear_context, has_context, provide_context,
        remove_context, use_context,
    };
}
