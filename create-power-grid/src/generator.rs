//! The generator and motor machines' plain logic, ported from upstream's
//! `RotorBehaviour`, `WindingBlockEntity`, `ElectricMotorBlockEntity` and
//! `ConstantSpeedMotorBlockEntity`.
//!
//! The rotor is integrated here, the winding's field is computed from its coil
//! current here, and the motors' speed is computed from their voltage here; the
//! block entities in [`crate::device`] read and write the world around them.
//! Values are upstream's config defaults (`CGenerator`, `CKinetics`,
//! `CElectricity`), since the port has no config system.

/// `CGenerator.rotorKp`, the proportional factor of a rotor's force source.
pub const ROTOR_KP: f32 = 0.85;
/// `CGenerator.rotorKd`, the differential factor.
pub const ROTOR_KD: f32 = 0.002;
/// `CGenerator.rotorRPMMax`: the rotor's speed limit, past which it breaks.
pub const ROTOR_RPM_MAX: f32 = 272.0;
/// `CGenerator.rotorSegmentFriction`, per assembly segment.
pub const ROTOR_SEGMENT_FRICTION: f32 = 0.25;
/// `CGenerator.generatorRotorInertia`.
pub const GENERATOR_ROTOR_INERTIA: f32 = 0.5;
/// `CGenerator.generatorInductionRotorInertia`.
pub const GENERATOR_INDUCTION_ROTOR_INERTIA: f32 = 0.5;
/// `CGenerator.generatorLargeInductionRotorInertia`.
pub const GENERATOR_LARGE_INDUCTION_ROTOR_INERTIA: f32 = 2.0;
/// `CGenerator.generatorCommutatorInertia`.
pub const GENERATOR_COMMUTATOR_INERTIA: f32 = 0.1;
/// `CGenerator.generatorClutchInertia`.
pub const GENERATOR_CLUTCH_INERTIA: f32 = 0.1;
/// `CGenerator.windingCoilConstant`: RPM to volts through the field.
pub const WINDING_COIL_CONSTANT: f32 = 5.0;
/// `CGenerator.fieldSaturationCurrent`.
pub const FIELD_SATURATION_CURRENT: f32 = 2.0;
/// `CKinetics.torqueForStress`.
pub const TORQUE_FOR_STRESS: f32 = 15.0;
/// `CElectricity.motorMinimumLoad`.
pub const MOTOR_MINIMUM_LOAD: f32 = 0.05;
/// `CElectricity.motorDynamicResistance`, on by default.
pub const MOTOR_DYNAMIC_RESISTANCE: bool = true;
/// Create's `maxRotationSpeed` default, upstream `PowerGrid.maxRPM`.
pub const MAX_RPM: f32 = 256.0;
/// `ElectricMotorBlockEntity.CONVERSION_CONSTANT`, `94.24778`: 30 pi, RPM per
/// (watt per stress unit).
pub const MOTOR_CONVERSION: f64 = 94.247_779_846_191_4;
/// The motor's block stress capacity (`CStress.setCapacity(64)`).
pub const MOTOR_CAPACITY: f32 = 64.0;
/// The motor's winding resistance (`CResistance.setResistance(25.6)`).
pub const MOTOR_RESISTANCE: f64 = 25.6;
/// The motor's lazy tick period (`setLazyTickRate(4)`), over which its speed averages.
pub const AVERAGING_TICKS: u32 = 4;
/// The winding's base resistance (`WindingBlockEntity.resistance`).
pub const WINDING_RESISTANCE: f64 = 0.1;
/// The winding coil's inductance is a hundredth of its resistance.
pub const WINDING_INDUCTANCE_RATIO: f64 = 0.01;

/// `ElectricWire.setResistance` below this is a short.
pub const MIN_WIRE_RESISTANCE: f64 = 1e-6;

/// `WindingBlockEntity.fieldStrength`: a winding's magnetic field from its
/// coil current, saturating at [`FIELD_SATURATION_CURRENT`].
pub fn winding_field(current: f64) -> f64 {
    let saturation = f64::from(FIELD_SATURATION_CURRENT);
    let field = saturation * (1.5 * current / saturation).tanh() + current * 0.05;
    field * f64::from(WINDING_COIL_CONSTANT) + 0.001
}

/// Java's `Math.signum`: zero for zero, unlike Rust's `f32::signum` (which
/// calls positive zero positive).
pub fn java_signum(value: f32) -> f32 {
    if value > 0.0 {
        1.0
    } else if value < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// The current below which a rotor's speed snaps to zero, `RotorBehaviour.tick`.
pub const ROTOR_STOP_SPEED: f32 = 0.01;
/// The force below which a coupling's push is ignored, `RotorBehaviour.applyTickForce`.
pub const ROTOR_MIN_FORCE: f32 = 0.001;

/// One rotor tick's outcome.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RotorTick {
    /// The new angular velocity in RPM.
    pub angular_velocity: f32,
    /// The friction force that was taken off.
    pub friction: f32,
}

/// `RotorBehaviour.tick`'s integration: friction, then `F / 20 / inertia`.
pub fn rotor_tick(
    inertia: f32,
    segments: i32,
    angular_velocity: f32,
    total_force: f32,
) -> RotorTick {
    if inertia <= 0.0 {
        return RotorTick {
            angular_velocity: 0.0,
            friction: 0.0,
        };
    }
    let friction = (angular_velocity * 20.0 * inertia)
        .abs()
        .min(segments.max(0) as f32 * ROTOR_SEGMENT_FRICTION);
    let force = total_force - java_signum(angular_velocity) * friction;
    let mut next = angular_velocity + force / 20.0 / inertia;
    if next.abs() < ROTOR_STOP_SPEED || next.is_nan() {
        next = 0.0;
    }
    RotorTick {
        angular_velocity: next,
        friction,
    }
}

/// What the rotor's speed limit decided.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpeedLimit {
    /// Still under the limit.
    Fine,
    /// Past it: the speed is clamped, and the overspeed count is returned.
    Clamped { speed: f32, overspeed_ticks: i32 },
    /// Past it for five ticks: the rotor block is destroyed.
    Destroy,
}

/// `RotorBehaviour.tick`'s overspeed check: over `max` the speed is clamped and
/// a counter grows; at five the block is destroyed.
pub fn limit_rotor_speed(
    angular_velocity: f32,
    max: f32,
    overspeed_ticks: &mut i32,
) -> SpeedLimit {
    let speed = angular_velocity.abs();
    if speed > max {
        *overspeed_ticks += 1;
        if *overspeed_ticks >= 5 {
            return SpeedLimit::Destroy;
        }
        SpeedLimit::Clamped {
            speed: max * java_signum(angular_velocity),
            overspeed_ticks: *overspeed_ticks,
        }
    } else {
        *overspeed_ticks = 0;
        SpeedLimit::Fine
    }
}

/// `ElectricMotorBlockEntity.calculateSpeed`: the speed a motor's coil drives
/// it at, `(V^2 / R) / torque * 30 pi`.
pub fn motor_speed(voltage: f64, resistance: f64, torque: f64) -> f64 {
    let power = voltage * voltage / resistance;
    power / torque * MOTOR_CONVERSION
}

/// The speed one tick adds to a motor's average, signed by the coil current's
/// direction.
pub fn motor_speed_step(
    voltage: f64,
    resistance: f64,
    torque: f64,
    current: f64,
) -> f64 {
    let speed = motor_speed(voltage, resistance, torque);
    // Java's Math.signum on the double current: a current too small for f32
    // still has a direction.
    if current > 0.0 {
        speed
    } else if current < 0.0 {
        -speed
    } else {
        0.0
    }
}

/// The averaged speed the lazy tick turns into a generated speed:
/// `(avgSpeed / 5) as int`, clamped to `max`, with the average reset.
pub fn averaged_speed(avg_speed: &mut f32, max: f32) -> i32 {
    let speed = (*avg_speed / 5.0) as i32;
    *avg_speed = 0.0;
    (speed as f32).clamp(-max, max) as i32
}

/// The load a motor runs at from its network's figures, `updateFromNetwork`:
/// `clamp(stress / capacity, min, 1)`, or the minimum when the capacity is
/// zero or unusable (the bytecode tests the first argument, Create's capacity).
pub fn motor_load(capacity: f32, stress: f32) -> f32 {
    if capacity == 0.0 || !capacity.is_finite() {
        MOTOR_MINIMUM_LOAD
    } else {
        (stress / capacity).clamp(MOTOR_MINIMUM_LOAD, 1.0)
    }
}

/// The coil resistance a motor shows its supply at `load`: the winding's
/// resistance divided by the load.
pub fn motor_coil_resistance(resistance: f64, load: f32) -> f64 {
    if !MOTOR_DYNAMIC_RESISTANCE {
        return resistance;
    }
    resistance / f64::from(load.max(MOTOR_MINIMUM_LOAD))
}

/// The stress a generator's electromagnetic force amounts to,
/// `GeneratorClutchBlockEntity.sourceForce` inverted:
/// `force * 30 / (pi * torqueForStress)`.
pub fn stress_from_force(force: f32) -> f32 {
    force.abs() * 30.0 / (std::f32::consts::PI * TORQUE_FOR_STRESS)
}

/// The kinetic impact per RPM for a generator holding back `stress` at `rpm`.
pub fn impact_from_stress(stress: f32, rpm: f32) -> f32 {
    stress / rpm.abs().max(1.0)
}

/// A rotor's speed clamped to Create's maximum, as `RotorBehaviour` clamps to
/// `PowerGrid.maxRPM`.
pub fn clamp_rpm(rpm: f32) -> f32 {
    rpm.clamp(-MAX_RPM, MAX_RPM)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_windings_field_saturates_with_its_current() {
        // At zero current only the 0.001 offset is left.
        assert!((winding_field(0.0) - 0.001).abs() < 1e-9);
        // The saturation term saturates at 2 T, the linear term does not.
        let saturation = f64::from(FIELD_SATURATION_CURRENT);
        for current in [0.5, 1.0, 2.0, 10.0] {
            let expected =
                (saturation * (1.5 * current / saturation).tanh() + current * 0.05)
                    * f64::from(WINDING_COIL_CONSTANT)
                    + 0.001;
            assert!((winding_field(current) - expected).abs() < 1e-9, "{current}");
        }
        // Past saturation only the linear term moves: 2 A is 0.05 * 2 * 5 V
        // apart from 1 A, plus the tanh's last bit.
        let flat = winding_field(100.0) - winding_field(98.0);
        assert!((flat - 0.5).abs() < 0.02, "{flat}");
    }

    #[test]
    fn a_rotor_integrates_force_over_inertia() {
        // No force, no speed.
        assert_eq!(rotor_tick(0.5, 1, 0.0, 0.0).angular_velocity, 0.0);
        // A force of 10 on inertia 0.5 for one tick adds 10 / 20 / 0.5 = 1 RPM.
        let tick = rotor_tick(0.5, 1, 0.0, 10.0);
        assert!((tick.angular_velocity - 1.0).abs() < 1e-6);
        // Friction is min(|w * 20 * inertia|, segments * 0.25): at 100 RPM
        // with inertia 0.5 the first term is 1000, so one segment gives 0.25.
        let tick = rotor_tick(0.5, 1, 100.0, 0.0);
        assert!((tick.friction - 0.25).abs() < 1e-6);
        // Speed below the stop speed snaps to zero.
        assert_eq!(rotor_tick(0.5, 1, 0.005, 0.0).angular_velocity, 0.0);
        // No inertia is no motion.
        assert_eq!(rotor_tick(0.0, 4, 50.0, 100.0).angular_velocity, 0.0);
    }

    #[test]
    fn an_overspeeding_rotor_is_clamped_then_destroyed() {
        let mut ticks = 0;
        assert_eq!(limit_rotor_speed(100.0, 272.0, &mut ticks), SpeedLimit::Fine);
        assert_eq!(ticks, 0);
        for i in 1..5 {
            match limit_rotor_speed(-300.0, 272.0, &mut ticks) {
                SpeedLimit::Clamped { speed, overspeed_ticks } => {
                    assert_eq!(speed, -272.0);
                    assert_eq!(overspeed_ticks, i);
                }
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(limit_rotor_speed(300.0, 272.0, &mut ticks), SpeedLimit::Destroy);
        // Coming back under the limit resets the count.
        let mut ticks = 3;
        assert_eq!(limit_rotor_speed(10.0, 272.0, &mut ticks), SpeedLimit::Fine);
        assert_eq!(ticks, 0);
    }

    #[test]
    fn motor_speed_is_thirty_pi_per_watt_per_stress() {
        // 120 V over 25.6 ohm is 562.5 W, over 960 torque units.
        let speed = motor_speed(120.0, 25.6, 960.0);
        let expected = (120.0_f64 * 120.0 / 25.6) / 960.0 * MOTOR_CONVERSION;
        assert!((speed - expected).abs() < 1e-9);
        assert!((speed - 55.222_7).abs() < 1e-2, "{speed}");
        // Reversing the current reverses the step.
        assert!(motor_speed_step(120.0, 25.6, 960.0, -1.0) < 0.0);
        assert_eq!(motor_speed_step(120.0, 25.6, 960.0, 0.0), 0.0);
        // A current too small for an f32 still has a direction.
        let tiny = motor_speed_step(120.0, 25.6, 960.0, 1e-50);
        assert!(tiny > 0.0, "{tiny}");
        assert!(motor_speed_step(120.0, 25.6, 960.0, -1e-50) < 0.0);
    }

    #[test]
    fn the_average_resets_each_lazy_tick_and_clamps() {
        let mut avg = 1234.0;
        assert_eq!(averaged_speed(&mut avg, 256.0), 246);
        assert_eq!(avg, 0.0);
        let mut avg = -1234.0;
        assert_eq!(averaged_speed(&mut avg, 256.0), -246);
        let mut avg = 10_000.0;
        assert_eq!(averaged_speed(&mut avg, 256.0), 256);
    }

    #[test]
    fn a_motors_load_bounds_its_resistance() {
        assert_eq!(motor_load(0.0, 64.0), MOTOR_MINIMUM_LOAD);
        assert_eq!(motor_load(64.0, 16.0), 0.25);
        assert_eq!(motor_load(64.0, 256.0), 1.0);
        assert_eq!(motor_load(10_000.0, 1.0), MOTOR_MINIMUM_LOAD);
        // A sub-unit capacity still divides, as upstream's does.
        assert_eq!(motor_load(0.5, 0.1), 0.2);
        // An unusable capacity falls back to the minimum.
        assert_eq!(motor_load(f32::NAN, 1.0), MOTOR_MINIMUM_LOAD);
        // Resistance is divided by the load: a loaded motor draws more.
        assert!((motor_coil_resistance(25.6, 0.25) - 102.4).abs() < 1e-6);
        // The f32 minimum load rounds in f64: within a hundredth of a percent.
        assert!((motor_coil_resistance(25.6, 0.0) - 512.0).abs() < 1e-4);
    }

    #[test]
    fn a_generators_force_becomes_stress() {
        // 15 torque per stress unit, and a full turn is 2 pi radians.
        let force = std::f32::consts::PI * TORQUE_FOR_STRESS;
        assert!((stress_from_force(force) - 30.0).abs() < 1e-4);
        assert_eq!(stress_from_force(-force), stress_from_force(force));
        // At 30 RPM the impact is one stress unit per RPM.
        assert!((impact_from_stress(30.0, 30.0) - 1.0).abs() < 1e-6);
        // A stopped rotor counts as one RPM, not infinity.
        assert!((impact_from_stress(30.0, 0.0) - 30.0).abs() < 1e-6);
    }
}
