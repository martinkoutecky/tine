//! Lists of all that an enum has.

/// `every!(State: Todo, Doing)`: a list of all values. It does not compile while one is missing.
macro_rules! every {
    ($Name:ident: $($value:ident),+ $(,)?) => {{
        const fn _none_is_missing(it: $Name) {
            match it {
                $($Name::$value => (),)+
            }
        }
        &[$($Name::$value),+]
    }};
}
pub(crate) use every;
