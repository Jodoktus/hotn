//! Filters: the finished picture as letters, comic dots, a blueprint and more, or through a shader of your own.
//!
//! ```no_run
//! use hotn::prelude::*;
//! # fn draw(gfx: &mut Gfx, frame: &mut Frame) -> Result<(), String> {
//! // One that is there already. Like all screen effects, it holds for one frame.
//! frame.globals.set_filter(Filter::Ascii, 1.0);
//!
//! // One of your own. Add it once, and use it as often as you like.
//! let waves = gfx.add_filter("
//!     fn effect(at: vec2<f32>, color: vec3<f32>) -> vec3<f32> {
//!         return picture_at(at + vec2<f32>(sin(at.y * 0.1 + seconds() * 3.0) * 4.0, 0.0));
//!     }
//! ")?;
//! frame.globals.set_filter(waves, 1.0);
//! # Ok(())
//! # }
//! ```
//!
//! # Your own
//!
//! It is written in [WGSL](https://www.w3.org/TR/WGSL/), the shader language of browsers, and works the same with
//! Vulkan. It needs a function `effect` as above, which is called for every pixel of the screen. `at` is where that
//! is on the small picture, `color` is what is there, and what you return is shown instead. Colours go from 0 to 1.
//! These functions are there for you:
//!
//! | Function | Gives you |
//! |---|---|
//! | `picture_at(at)` | The colour at any other place |
//! | `interface_at(at)` | 1 where text covers the picture, else 0. `mix(new, color, interface_at(at))` keeps text readable |
//! | `brightness(color)` | How bright a colour looks |
//! | `slope_at(at)` | How much brighter it gets to the right and downwards, which finds edges |
//! | `picture_size()` | Width and height of the small picture |
//! | `screen_scale()` | How many pixels of the screen are as wide as one of the small picture |
//! | `seconds()` | What [`Globals::set_time`] was given |
//! | `size_or(normal)` | What [`Globals::set_filter_size`] was given, or `normal` |
//! | `values()` | The four numbers from [`Globals::set_filter_values`] |
//! | `hash(at)` | A random number from 0 to 1, always the same for the same place |

use crate::gfx::{Globals, R};

/// What the finished picture is turned into. Give it to [`Globals::set_filter`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Filter {
    /// The picture as it is.
    #[default]
    None,
    /// Coloured letters on black, with lines along edges. The size is the height of a letter, normally 6.
    Ascii,
    /// Printed in dots of three inks, like an old comic. The size is that of the dots, normally 3.
    Dots,
    /// Four shades of green, like an old handheld console. The size is that of its pixels, normally 2.
    Handheld,
    /// The curved glass of an old television, with its stripes of red, green and blue.
    Tube,
    /// White lines on blue paper. The size is that of the squares, normally 16.
    Blueprint,
    /// Drawn with a pencil. The size is how far apart the strokes are, normally 3.
    Pencil,
    /// As a heat camera shows it, from dark blue over red to white.
    Heat,
    /// One of your own, from [`Gfx::add_filter`](crate::gfx::Gfx::add_filter).
    Own(u32),
}

/// The numbers of your own filters in the shader start here.
const OWN: u32 = 1000;

impl Filter {
    /// All that come with hotn, for a menu or a key that goes through them.
    pub const ALL: [Filter; 7] =
        [Filter::Ascii, Filter::Dots, Filter::Handheld, Filter::Tube, Filter::Blueprint, Filter::Pencil, Filter::Heat];

    /// Its name in small letters, such as `ascii`.
    pub fn name(self) -> &'static str {
        match self {
            Filter::None => "none",
            Filter::Ascii => "ascii",
            Filter::Dots => "dots",
            Filter::Handheld => "handheld",
            Filter::Tube => "tube",
            Filter::Blueprint => "blueprint",
            Filter::Pencil => "pencil",
            Filter::Heat => "heat",
            Filter::Own(_) => "own",
        }
    }

    /// The one with this name, if it comes with hotn.
    pub fn named(name: &str) -> Option<Filter> {
        std::iter::once(Filter::None).chain(Filter::ALL).find(|f| f.name() == name)
    }

    /// What the shader calls it.
    fn number(self) -> f32 {
        match self {
            Filter::None => 0.0,
            Filter::Own(n) => OWN.saturating_add(n) as f32,
            _ => (Filter::ALL.iter().position(|f| *f == self).unwrap_or(0) + 1) as f32,
        }
    }
}

impl Globals {
    /// Turns the finished picture into something else, such as letters. `strength` goes from 0 to 1, and in between
    /// you see both. See [`crate::filter`].
    pub fn set_filter(&mut self, filter: Filter, strength: f32) {
        self.look[0][0] = filter.number();
        self.look[0][1] = strength.clamp(0.0, 1.0);
    }

    /// How large the letters, dots or squares of the filter are, in pixels of the small picture. [`Filter`] says what is
    /// normal for each. 0 goes back to that.
    pub fn set_filter_size(&mut self, size: f32) {
        self.look[0][2] = size.max(0.0);
    }

    /// Four numbers for a filter of your own, which gets them from `values()`.
    pub fn set_filter_values(&mut self, values: [f32; 4]) {
        self.look[1] = values;
    }

    /// Which of your own filters it is, if it is one.
    pub(crate) fn own_filter(&self) -> Option<usize> {
        (self.look[0][0] as usize).checked_sub(OWN as usize)
    }
}

/// Finds mistakes in a filter of your own, without a renderer. [`Gfx::add_filter`](crate::gfx::Gfx::add_filter) does
/// so by itself.
pub fn check(code: &str) -> R<()> {
    compile(code).map(|_| ())
}

/// The whole shader. The filter comes first, so that line numbers in messages are those of its author.
pub(crate) fn whole(code: &str) -> String {
    format!("{code}\n{}", include_str!("../shaders/post.wgsl"))
}

pub(crate) fn compile(code: &str) -> R<(naga::Module, naga::valid::ModuleInfo)> {
    let whole = whole(code);
    let say = |line: Option<u32>, text: String| match line {
        // Showing lines of hotn itself would help nobody.
        Some(line) if line as usize > code.lines().count() => {
            let first = text.lines().next().unwrap_or("");
            format!("filter: something is wrong at the end of the code, or it uses a name that hotn has already. Is a bracket missing? {first}")
        }
        _ => format!("filter: {text}"),
    };
    let module = naga::front::wgsl::parse_str(&whole)
        .map_err(|e| say(e.location(&whole).map(|l| l.line_number), e.emit_to_string_with_path(&whole, "filter")))?;
    let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
        .validate(&module)
        .map_err(|e| say(e.location(&whole).map(|l| l.line_number), e.emit_to_string_with_path(&whole, "filter")))?;
    Ok((module, info))
}

/// What to say when a frame asks for a filter that is not there.
pub(crate) fn missing(n: usize, there: usize) -> String {
    format!("filter {n} was not added to this Gfx, which has {there} of your own")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_go_both_ways() {
        for f in Filter::ALL {
            assert_eq!(Filter::named(f.name()), Some(f));
        }
        assert_eq!(Filter::named("none"), Some(Filter::None));
        assert_eq!(Filter::named("own"), None);
    }

    #[test]
    fn mistakes_are_found_where_they_are() {
        let good = "fn effect(at: vec2<f32>, color: vec3<f32>) -> vec3<f32> { return picture_at(at) * values().x + hash(at) * seconds(); }";
        check(good).unwrap();
        let wrong = check("fn effect(at: vec2<f32>, color: vec3<f32>) -> vec3<f32> {\n    return colour;\n}").unwrap_err();
        assert!(wrong.contains("colour") && wrong.contains("filter:2:"), "{wrong}");
        let types = check("fn effect(at: vec2<f32>, color: vec3<f32>) -> vec3<f32> {\n    return at;\n}").unwrap_err();
        assert!(types.contains("filter:"), "{types}");
        assert!(check("").unwrap_err().contains("effect"));
        // An open bracket shows only in what comes after.
        let open = check("fn effect(at: vec2<f32>, color: vec3<f32>) -> vec3<f32> {\n    return color;").unwrap_err();
        assert!(open.contains("bracket") && !open.contains("Globals {"), "{open}");
    }
}
