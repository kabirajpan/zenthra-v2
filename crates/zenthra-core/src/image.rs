use std::hash::{Hash, Hasher};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum ImageSource {
    Path(PathBuf),
    Bytes(std::sync::Arc<[u8]>),
    Thumbnail(PathBuf),
    Rgba {
        id: u64,
        width: u32,
        height: u32,
        pixels: std::sync::Arc<[u8]>,
    },
    /// Reusable streaming GPU texture slot keyed solely by `slot_id`.
    /// Updating `seq` uploads pixels in place via `queue.write_texture` without re-allocating GPU textures
    /// or hashing multi-megabyte pixel buffers on every frame.
    StreamRgba {
        slot_id: u64,
        seq: u64,
        width: u32,
        height: u32,
        pixels: std::sync::Arc<[u8]>,
    },
}

impl PartialEq for ImageSource {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Path(a), Self::Path(b)) => a == b,
            (Self::Bytes(a), Self::Bytes(b)) => {
                (std::sync::Arc::ptr_eq(a, b)) || (a.as_ref() == b.as_ref())
            }
            (Self::Thumbnail(a), Self::Thumbnail(b)) => a == b,
            (
                Self::Rgba {
                    id: id_a,
                    width: wa,
                    height: ha,
                    pixels: pa,
                },
                Self::Rgba {
                    id: id_b,
                    width: wb,
                    height: hb,
                    pixels: pb,
                },
            ) => id_a == id_b && wa == wb && ha == hb && std::sync::Arc::ptr_eq(pa, pb),
            (Self::StreamRgba { slot_id: a, .. }, Self::StreamRgba { slot_id: b, .. }) => a == b,
            _ => false,
        }
    }
}

impl Eq for ImageSource {}

impl Hash for ImageSource {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Self::Path(p) => {
                0u8.hash(state);
                p.hash(state);
            }
            Self::Bytes(b) => {
                1u8.hash(state);
                b.hash(state);
            }
            Self::Thumbnail(p) => {
                2u8.hash(state);
                p.hash(state);
            }
            Self::Rgba {
                id,
                width,
                height,
                pixels,
            } => {
                3u8.hash(state);
                id.hash(state);
                width.hash(state);
                height.hash(state);
                (std::sync::Arc::as_ptr(pixels) as *const u8 as usize).hash(state);
            }
            Self::StreamRgba { slot_id, .. } => {
                4u8.hash(state);
                slot_id.hash(state);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectFit {
    Contain,
    Cover,
    Fill,
    None,
    ScaleDown,
}

impl Default for ObjectFit {
    fn default() -> Self {
        ObjectFit::Contain
    }
}
