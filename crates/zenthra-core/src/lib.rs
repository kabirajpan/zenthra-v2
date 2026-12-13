// crates/zenthra-core/src/lib.rs

pub mod color;
pub mod element;
pub mod event;
pub mod glyph;
pub mod gradient;
pub mod id;
pub mod image;
pub mod rect;
pub mod render_mode;
pub mod response;
pub mod style;
pub mod widget;

pub use color::Color;
pub use element::{Role, SemanticNode};
pub use event::{Event, EventResponse};
pub use glyph::GlyphInstance;
pub use gradient::{
    Background, ColorStop, Direction, Gradient, IntoAnchor, IntoMeshPoints, IntoStops,
};
pub use id::Id;
pub use image::{ImageSource, ObjectFit};
pub use rect::{Point, Rect, Size};
pub use render_mode::RenderMode;
pub use response::Response;
pub use style::{
    blur, Align, BackdropFilter, Border, BorderAlignment, BorderRadius, BoxStyle, EdgeInsets,
    Filter, GradientDirection, IntoBorder, Placement, PopoverAlign, Styleable,
};
pub use widget::Widget;
