//! The v1 field lists live beside their device types. Construct each type by
//! name with no ".." so adding a member forces a decision about persistence.
//! Fields are required unless marked "= default". The decoder accepts a legacy
//! spelling after "|". Fields in "skip" are rebuilt locally, while "read_only"
//! consumes obsolete state without writing it back.

macro_rules! state_object {
    (@get $name:ident) => {
        $crate::save_state::json::required($name, stringify!($name))?
    };
    (@get $name:ident = default) => {
        $name.unwrap_or_default()
    };
    ($input:ident, $($ty:ident)::+ {
        $($name:ident $(| $alias:literal)? $(= $default:ident)?),* $(,)?
    } $(skip { $($local:ident: $init:expr),* $(,)? })?
      $(read_only { $($old:ident),* $(,)? })?) => {{
        $(let mut $name = None;)*
        $($(let mut $old = None;)*)?
        $input.object(|key, value| match key {
            $(stringify!($name) $(| $alias)? => value.field(&mut $name),)*
            $($(stringify!($old) => value.field(&mut $old),)*)?
            _ => value.skip(32),
        })?;
        $($ty)::+ {
            $($name: state_object!(@get $name $(= $default)?),)*
            $($($local: $init,)*)?
            $($($old: $old.unwrap_or_default(),)*)?
        }
    }};
}

macro_rules! state_fields {
    ($ty:ident { $($name:ident $(| $alias:literal)? $(= $default:ident)?),* $(,)? }
        $($extra:tt)*) => {
        impl $crate::save_state::json::State for $ty {
            fn write(&self, out: &mut String) {
                out.push('{');
                $($crate::save_state::json::field(out, stringify!($name), &self.$name);)*
                out.push('}');
            }

            fn read(input: &mut $crate::save_state::json::Reader<'_>) -> std::io::Result<Self> {
                Ok(state_object!(input, Self {
                    $($name $(| $alias)? $(= $default)?),*
                } $($extra)*))
            }
        }
    };
}

// A unit variant is a string. Other variants have a single key, with either
// one value (e.g. a CGB revision) or a named record (mapper registers).
macro_rules! state_enum {
    ($ty:ident { $($unit:ident),* $(,)? }
        $(values { $($newtype:ident),* $(,)? })?
        $(records { $($record:ident { $($name:ident $(= $default:ident)?),* $(,)? }),* $(,)? })?
    ) => {
        impl $crate::save_state::json::State for $ty {
            fn write(&self, out: &mut String) {
                match self {
                    $(Self::$unit => out.push_str(concat!("\"", stringify!($unit), "\"")),)*
                    $($(Self::$newtype(value) => {
                        out.push('{');
                        $crate::save_state::json::field(out, stringify!($newtype), value);
                        out.push('}');
                    },)*)?
                    $($(Self::$record { $($name),* } => {
                        out.push_str(concat!("{\"", stringify!($record), "\":{"));
                        $($crate::save_state::json::field(out, stringify!($name), $name);)*
                        out.push_str("}}");
                    },)*)?
                }
            }

            fn read(input: &mut $crate::save_state::json::Reader<'_>) -> std::io::Result<Self> {
                let (tag, payload) = input.variant()?;
                let variant = match (tag.as_ref(), payload) {
                    $((stringify!($unit), false) => Self::$unit,)*
                    $($((stringify!($newtype), true) => Self::$newtype(
                        $crate::save_state::json::State::read(input)?
                    ),)*)?
                    $($((stringify!($record), true) => state_object!(input, Self::$record {
                        $($name $(= $default)?),*
                    }),)*)?
                    _ => return Err($crate::save_state::invalid(concat!(
                        "Invalid save-state variant for ", stringify!($ty)
                    ))),
                };
                if payload {
                    input.expect("}")?;
                }
                Ok(variant)
            }
        }
    };
}
