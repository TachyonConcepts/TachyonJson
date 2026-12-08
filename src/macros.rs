/// Writes JSON into a `Vec<u8>` or a [`TachyonBuffer`](crate::TachyonBuffer).
///
/// ```
/// use tachyon_json::{TachyonBuffer, json};
///
/// let mut buf = TachyonBuffer::<128>::new();
/// let (name, id) = ("Grace \"Amazing\" Hopper", 1906);
/// json!(buf, {
///     "id": id,
///     "name": name,
///     "admin": true,
///     "tags": ["navy", "cobol"],
///     "boss": null,
/// })
/// .unwrap();
/// assert_eq!(
///     buf.as_str(),
///     r#"{"id":1906,"name":"Grace \"Amazing\" Hopper","admin":true,"tags":["navy","cobol"],"boss":null}"#
/// );
/// ```
///
/// Everything that is known while compiling is put together while compiling:
/// keys, already escaped, brackets, commas, `null`, `true` and `false`. The
/// example above runs as three copies of constant bytes, two values and an
/// array of two. Values are any expression whose type implements
/// [`Encode`](crate::Encode).
///
/// Keys have to be string literals. A value with a comma at the top level,
/// such as a generic call `f::<A, B>()`, needs parentheses around it.
///
/// Returns `Result<(), S::Error>`: [`Full`](crate::Full) when a
/// `TachyonBuffer` runs out of room, in which case nothing of this call is
/// left in it, and `Infallible` for a `Vec`.
#[macro_export]
macro_rules! json {
    ($out:expr, $($json:tt)+) => {{
        #[allow(unused_imports)]
        use $crate::Sink as _;
        let __out = $out.__tachyon_sink();
        let __mark = $crate::Sink::mark(__out);
        let __result = 'json: {
            $crate::__json!(@value [__out 'json] [] [] [] $($json)+)
        };
        if __result.is_err() {
            $crate::Sink::rewind(__out, __mark);
        }
        __result
    }};
}

// A token muncher. The state, in brackets after the rule name:
//   [sink label]   where to write, and the block to break out of on error
//   [parts]        constant pieces seen since the last value
//   [code]         statements produced so far
//   [stack]        open containers, innermost first: o for objects, a for arrays
// The contents of a container are spliced into the input, followed by @end.
#[doc(hidden)]
#[macro_export]
macro_rules! __json {
    // A value.
    (@value $c:tt [$($p:tt)*] $code:tt $stack:tt {} $($rest:tt)*) => {
        $crate::__json!(@after $c [$($p)* (Raw "{}")] $code $stack $($rest)*)
    };
    (@value $c:tt [$($p:tt)*] $code:tt [$($stack:tt)*] { $($inner:tt)+ } $($rest:tt)*) => {
        $crate::__json!(@key $c [$($p)* (Raw "{")] $code [o $($stack)*] $($inner)+ @end $($rest)*)
    };
    (@value $c:tt [$($p:tt)*] $code:tt $stack:tt [] $($rest:tt)*) => {
        $crate::__json!(@after $c [$($p)* (Raw "[]")] $code $stack $($rest)*)
    };
    (@value $c:tt [$($p:tt)*] $code:tt [$($stack:tt)*] [ $($inner:tt)+ ] $($rest:tt)*) => {
        $crate::__json!(@value $c [$($p)* (Raw "[")] $code [a $($stack)*] $($inner)+ @end $($rest)*)
    };
    (@value $c:tt [$($p:tt)*] $code:tt $stack:tt null $($rest:tt)*) => {
        $crate::__json!(@after $c [$($p)* (Raw "null")] $code $stack $($rest)*)
    };
    (@value $c:tt [$($p:tt)*] $code:tt $stack:tt true $($rest:tt)*) => {
        $crate::__json!(@after $c [$($p)* (Raw "true")] $code $stack $($rest)*)
    };
    (@value $c:tt [$($p:tt)*] $code:tt $stack:tt false $($rest:tt)*) => {
        $crate::__json!(@after $c [$($p)* (Raw "false")] $code $stack $($rest)*)
    };
    (@value $c:tt $p:tt $code:tt $stack:tt $($rest:tt)+) => {
        $crate::__json!(@expr $c $p $code $stack [] $($rest)+)
    };

    // An expression: everything up to the next comma or the end.
    (@expr $c:tt $p:tt $code:tt $stack:tt [$($e:tt)+] , $($rest:tt)*) => {
        $crate::__json!(@emit $c $p $code $stack [$($e)+] , $($rest)*)
    };
    (@expr $c:tt $p:tt $code:tt $stack:tt [$($e:tt)+] @end $($rest:tt)*) => {
        $crate::__json!(@emit $c $p $code $stack [$($e)+] @end $($rest)*)
    };
    (@expr $c:tt $p:tt $code:tt $stack:tt [$($e:tt)+]) => {
        $crate::__json!(@emit $c $p $code $stack [$($e)+])
    };
    (@expr $c:tt $p:tt $code:tt $stack:tt [$($e:tt)*] $t:tt $($rest:tt)*) => {
        $crate::__json!(@expr $c $p $code $stack [$($e)* $t] $($rest)*)
    };

    // Flush the constant pieces, then write the value.
    (@emit [$o:ident $l:lifetime] [$($p:tt)*] [$($code:tt)*] $stack:tt [$($e:tt)+] $($rest:tt)*) => {
        $crate::__json!(@after [$o $l] [] [
            $($code)*
            $crate::__json_piece!($o $l $($p)*);
            let r = $crate::Encode::encode(&($($e)+), $o);
            if r.is_err() {
                break $l r;
            }
        ] $stack $($rest)*)
    };

    // After a value: the end, a comma, or the end of a container.
    (@after $c:tt $p:tt $code:tt []) => {
        $crate::__json!(@finish $c $p $code)
    };
    (@after $c:tt $p:tt $code:tt $stack:tt , @end $($rest:tt)*) => {
        $crate::__json!(@after $c $p $code $stack @end $($rest)*)
    };
    (@after $c:tt [$($p:tt)*] $code:tt [o $($stack:tt)*] @end $($rest:tt)*) => {
        $crate::__json!(@after $c [$($p)* (Raw "}")] $code [$($stack)*] $($rest)*)
    };
    (@after $c:tt [$($p:tt)*] $code:tt [a $($stack:tt)*] @end $($rest:tt)*) => {
        $crate::__json!(@after $c [$($p)* (Raw "]")] $code [$($stack)*] $($rest)*)
    };
    (@after $c:tt [$($p:tt)*] $code:tt [o $($stack:tt)*] , $($rest:tt)+) => {
        $crate::__json!(@key $c [$($p)* (Raw ",")] $code [o $($stack)*] $($rest)+)
    };
    (@after $c:tt [$($p:tt)*] $code:tt [a $($stack:tt)*] , $($rest:tt)+) => {
        $crate::__json!(@value $c [$($p)* (Raw ",")] $code [a $($stack)*] $($rest)+)
    };
    (@after $c:tt $p:tt $code:tt $stack:tt $($rest:tt)+) => {
        ::core::compile_error!(::core::concat!(
            "json!: expected a comma or the end, found `",
            ::core::stringify!($($rest)+),
            "`"
        ))
    };

    // A key in an object.
    (@key $c:tt [$($p:tt)*] $code:tt $stack:tt $k:literal : $($rest:tt)+) => {
        $crate::__json!(@value $c [$($p)* (Key $k) (Raw ":")] $code $stack $($rest)+)
    };
    (@key $c:tt $p:tt $code:tt $stack:tt $($rest:tt)*) => {
        ::core::compile_error!(::core::concat!(
            "json!: expected \"key\": value, found `",
            ::core::stringify!($($rest)*),
            "`"
        ))
    };

    (@finish [$o:ident $l:lifetime] [$($p:tt)*] [$($code:tt)*]) => {{
        $($code)*
        $crate::__json_piece!($o $l $($p)*);
        ::core::result::Result::Ok(())
    }};
}

// Glues constant pieces into one array at compile time and writes it with
// one copy of a known length, which compiles down to a few stores.
#[doc(hidden)]
#[macro_export]
macro_rules! __json_piece {
    ($o:ident $l:lifetime) => {};
    ($o:ident $l:lifetime $(($kind:ident $s:expr))+) => {{
        const PARTS: &[$crate::__private::Part] = &[$($crate::__private::Part::$kind($s)),+];
        const LEN: usize = $crate::__private::piece_len(PARTS);
        const BYTES: [u8; LEN] = $crate::__private::piece::<LEN>(PARTS);
        // The whole Result is passed on, not taken apart: for a Vec the
        // error is Infallible, and newer compilers call `Err(e)` with an
        // uninhabited `e` unreachable code.
        let r = $crate::__private::put($o, &BYTES);
        if r.is_err() {
            break $l r;
        }
    }};
}
