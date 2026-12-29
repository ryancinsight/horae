//! Absolute Newton residual bound for one implicit step.

/// Absolute residual bound in the units of the caller-owned state.
///
/// The bound is the infinity norm of `y − y_n − h·f`, not a dimensionless
/// ratio. The state slice mixes component units, so this is not an aequitas
/// `Quantity<T, D>`. A dimensionless value does not type-check.
///
/// ```compile_fail,E0308
/// use aequitas::systems::si::quantities::Dimensionless;
/// use horae::integration::ResidualTolerance;
///
/// fn bound(tolerance: ResidualTolerance<f64>) {
///     let _ = tolerance;
/// }
///
/// let relative = Dimensionless::from_base(1.0e-8);
/// bound(ResidualTolerance::absolute(relative));
/// ```
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResidualTolerance<T> {
    absolute: T,
}

impl<T> ResidualTolerance<T> {
    /// Absolute residual bound in the units of the state.
    #[inline]
    #[must_use]
    pub const fn absolute(absolute: T) -> Self {
        Self { absolute }
    }

    /// Borrow the absolute residual bound.
    #[inline]
    #[must_use]
    pub const fn as_absolute(&self) -> &T {
        &self.absolute
    }

    /// Return the absolute residual bound.
    #[inline]
    #[must_use]
    pub fn into_absolute(self) -> T {
        self.absolute
    }
}
