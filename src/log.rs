#[cfg(feature = "log")]
macro_rules! debug {
    ( $($args:tt)* ) => {
        ::log::debug!( $($args)* )
    }
}

#[cfg(feature = "log")]
macro_rules! error {
    ( $($args:tt)* ) => {
        ::log::error!( $($args)* )
    }
}

#[cfg(feature = "log")]
macro_rules! info {
    ( $($args:tt)* ) => {
        ::log::info!( $($args)* )
    }
}

#[cfg(feature = "log")]
macro_rules! trace {
    ( $($args:tt)* ) => {
        ::log::trace!( $($args)* )
    }
}

#[cfg(not(feature = "log"))]
macro_rules! debug {
    ( $($args:tt)* ) => {
        ()
    };
}

#[cfg(not(feature = "log"))]
macro_rules! error {
    ( $($args:tt)* ) => {
        eprintln!( $($args)* )
    };
}

#[cfg(not(feature = "log"))]
macro_rules! info {
    ( $($args:tt)* ) => {
        ()
    };
}

#[cfg(not(feature = "log"))]
macro_rules! trace {
    ( $($args:tt)* ) => {
        ()
    };
}

pub(crate) use debug;
pub(crate) use error;
pub(crate) use info;
pub(crate) use trace;
