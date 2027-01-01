"""GT86 replay checks with synthetic inputs. The driving check needs the release replay example."""
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import numpy as np

from gt86_calibration import gear_delays, steering_ratio
import gt86_replay as gt


class ReplayTest(unittest.TestCase):
    def log(self, seconds, speed, gear, angle):
        if not gt.REPLAY.exists():
            self.skipTest("build the release replay example first")
        t = np.arange(0., seconds, .02)
        return dict(id="circle", t=t, v=np.full_like(t, speed), gear=np.full_like(t, gear),
                    throttle=np.full_like(t, .09), brake=np.zeros_like(t),
                    steer=np.radians(angle) * np.clip((t-3)/3, 0, 1))

    def circle(self, *args):
        log = self.log(*args)
        drive, = gt.run([log], {})
        return log["t"], drive

    def test_rack_does_not_turn_too_tightly_at_low_speed(self):
        # Eight development sessions at 9–10 m/s and 60–110° handwheel have median ratios of 15.22 to 17.45.
        t, drive = self.circle(14, 9.5, 2, 100)
        steady = t > 10
        self.assertFalse(drive["stopped"][steady].any())
        radius = drive["v"][steady] / drive["yaw_rate"][steady]
        ratio = np.radians(100) / np.arctan(gt.FIXED["wheelbase"] / radius)
        self.assertGreater(np.median(ratio), 15.2)
        self.assertLess(np.median(ratio), 17.5)

    def test_suspension_roll_stays_constant_as_the_car_circles(self):
        t, drive = self.circle(30, 25, 3, 30)
        steady = t > 12
        self.assertFalse(drive["stopped"][steady].any())
        self.assertGreater(np.trapezoid(drive["yaw_rate"][steady], t[steady]), np.pi)
        for axle in ("front", "rear"):
            roll = np.degrees(drive["roll_" + axle][steady])
            self.assertGreater(roll.mean(), 0.3)
            self.assertLess(np.ptp(roll), 0.05)

    def test_holding_force_is_what_the_tyres_lack(self):
        # The car's own free drive stands for the real one: it needs no force to follow that, and on less grip the rest.
        log = self.log(16, 25, 3, 30)
        real, = gt.run([log], {})
        log["hold"] = np.c_[real["yaw_rate"], real["beta"]]
        (own,), (worse,) = gt.run([log], {}), gt.run([log], {"grip": .9})
        steady = log["t"] > 10
        for axle in ("front", "rear"):
            force = real["side_" + axle][steady]
            self.assertGreater(force.min(), 3000)
            self.assertLess(np.abs(own["push_" + axle][steady]).max(), .01 * force.min())
            self.assertGreater(worse["push_" + axle][steady].min(), .02 * force.max())
            np.testing.assert_allclose((worse["side_" + axle] + worse["push_" + axle])[steady], force, rtol=.01)

    def test_holding_force_acts_at_the_axle_whose_tyres_push(self):
        # Kept straight with the wheel turned right, only the front tyres push, and to the right.
        log = self.log(12, 20, 3, 30)
        log["hold"] = np.zeros((len(log["t"]), 2))
        out, = gt.run([log], {})
        steady = log["t"] > 8
        force = out["side_front"][steady]
        self.assertGreater(force.min(), 3000)
        self.assertLess(np.abs(out["push_rear"][steady]).max(), .1 * force.min())
        for axle in ("front", "rear"):
            np.testing.assert_allclose(out["push_" + axle][steady], -out["side_" + axle][steady], atol=.03 * force.min())

    def test_a_car_let_go_drives_on_like_itself_and_a_livelier_one_turns_in(self):
        # The car's own free drive, its wheel turned to and fro, stands for the real one.
        log = self.log(20, 25, 3, 30)
        log["steer"] = np.radians(30) * np.clip(1.5 * np.sin(log["t"]), -1, 1)
        drive, = gt.run([log], {})
        log |= dict(yaw=drive["yaw_rate"], lat=drive["lat_g"])
        scores = [gt.let_go_score([log], gt.run(gt.let_go([log]), {"steering_ratio": x}))["all"] for x in (15.1, 14., 16.2)]
        (own, _), (_, lively), (_, lazy) = scores
        self.assertLess(own, 1)
        self.assertGreater(lively, 3)
        self.assertLess(lazy, -3)

    def test_a_surplus_off_the_brakes_is_not_read_as_gained_on_them(self):
        # Two corners at 0.4 g, the second braked. Ours has 0.1 of the load too much in both, and the brakes take 0.2 from each car.
        t = np.arange(0., 20., .02)
        turning, braked = (t % 10 > 3) & (t % 10 < 8), t > 10
        real, load = np.where(turning, .4 - .2 * braked, 0.) * 7000, np.full_like(t, 7000.)
        log = dict(t=t, v=np.full_like(t, 25.), lat=.4 * turning, yaw=.157 * turning, steer=np.zeros_like(t), throttle=np.zeros_like(t),
                   brake=.5 * (turning & braked), hold=np.zeros((len(t), 2)))
        out = dict(held=np.ones_like(t), stopped=np.zeros_like(t))
        for axle in ("front", "rear"):
            out |= {"side_" + axle: real + 700 * turning, "push_" + axle: -700. * turning, "load_" + axle: load, "drive_" + axle: 0 * t}
        rows = gt.axle_forces([log], [out])
        for axle in ("front", "rear"):
            ours, was, corners = rows["side force over load gained on the brakes, " + axle]
            self.assertAlmostEqual(ours, -.2, places=2)
            self.assertAlmostEqual(was, -.2, places=2)
            self.assertEqual(corners, 1)

    def test_a_rear_that_slips_only_where_the_road_gives_less_is_not_read_as_weaker(self):
        # Two corners at 1.1 g. On the second's poorer road ours has 0.1 of the load too much at both axles, and only there is
        # the rear past 5 deg.
        t = np.arange(0., 20., .02)
        turning, poor = (t % 10 > 3) & (t % 10 < 8), t > 10
        slip = -np.radians(np.where(poor, 6., 3.)) * turning
        steer = (np.radians(6.) * turning + slip) * gt.calibrated({})["steering_ratio"]
        log = dict(t=t, v=np.full_like(t, 25.), lat=1.1 * turning, yaw=0 * t, steer=steer, throttle=0 * t, brake=0 * t, hold=np.c_[0 * t, slip])
        out, over = dict(held=np.ones_like(t), stopped=np.zeros_like(t)), 700. * (turning & poor)
        for axle in ("front", "rear"):
            out |= {"side_" + axle: 7700. * turning + over, "push_" + axle: -over, "load_" + axle: np.full_like(t, 7000.), "drive_" + axle: 0 * t}
        rows = gt.axle_forces([log], [out])
        surplus = lambda axle, at: np.subtract(*rows[f"side force over load, {axle}, {at}"][:2])
        self.assertAlmostEqual(surplus("rear", "5-7 deg") - surplus("front", "5-7 deg"), .05, places=3)
        self.assertAlmostEqual(surplus("rear", "1.0-1.2 g"), surplus("front", "1.0-1.2 g"), places=3)

    def test_sideslip_comes_back_from_the_gps_course(self):
        # The tail out by 6 degrees in a right turn, the GPS ahead of the rear axle and late, the gyro 3 % off.
        t = np.arange(0., 30., .02)
        turn = np.where((t > 8) & (t < 16), .5 - .5 * np.cos((t - 8) * np.pi / 4), 0.)
        yaw, slip = .4 * turn, -np.radians(6.) * turn
        at_antenna = yaw + np.gradient(slip + np.arctan(gt.ANTENNA * yaw / 25.), t)
        s = dict(id="gps", t=t, v=np.full_like(t, 25.), yaw=1.03 * yaw, lat=np.zeros_like(t), vert_g=-np.ones_like(t),
                 gps_yaw_rate_dps=np.degrees(np.interp(t - gt.COURSE_LAG, t, at_antenna)))
        between = (t > 6) & (t < 18)
        found = gt.on_real_motion(s)["hold"][between, 1]
        np.testing.assert_allclose(np.degrees(found), np.degrees(slip[between]), atol=.3)
        s["gps_yaw_rate_dps"][600] = 4500.
        self.assertTrue(np.isnan(gt.on_real_motion(s)["hold"][between, 1]).all())

    def test_the_ground_leans_and_presses_the_car(self):
        # Kept straight on a road falling 10 % to the right and rising 5 %, in a dip that weighs a fifth more.
        log = self.log(12, 20, 3, 0)
        log |= dict(hold=np.zeros((len(log["t"]), 2)), ground=np.tile((.1, .05, 1.2), (len(log["t"]), 1)))
        level = log | dict(id="level", ground=np.tile(gt.FLAT, (len(log["t"]), 1)))
        here, there = gt.run([log, level], {})
        weight = gt.calibrated({})["mass"] * gt.G
        gain = lambda x: sum(np.mean((here[f"{x}_{axle}"] - there[f"{x}_{axle}"])[log["t"] > 8]) for axle in ("front", "rear")) / weight
        self.assertAlmostEqual(gain("push") + gain("side"), -.1, delta=.002)  # the tyres hold it to the left
        held = np.mean((here["hold_force"] - there["hold_force"])[log["t"] > 8]) / weight
        self.assertAlmostEqual(gain("drive") + held, .05, delta=.004)  # the pedals are the log's on both roads
        self.assertAlmostEqual(gain("load"), .2, delta=.004)

    def test_a_road_banked_into_a_right_turn_pulls_to_the_right(self):
        # A clockwise circle of 100 m, its left edge 5 % up and the way round 2 % up, driven 3 m outside its line.
        around = np.arange(0, 2 * np.pi, .01)
        metre = 1 / 111_320 / np.array([1, np.cos(np.radians(35))])
        at = lambda r: np.array([35, 139]) + r * np.c_[np.sin(around), -np.cos(around)] * metre
        surface = np.tile([.01, .02, 0, .05, 7, 7, 0, 0], (len(around), 1))
        gps = np.zeros((len(around), 3, 2))
        gps[:, :2, 0], gps[:, :2, 1] = at(100), at(101) - at(100)
        with tempfile.TemporaryDirectory() as folder, mock.patch.object(gt, "SURVEY", Path(folder)):
            np.savez(Path(folder) / "fuji_gp.npz", surface=surface, gps=gps, ds=1., scale=1.)
            ground = gt.on_the_ground("fuji", np.full(len(around), 30.), *at(103).T)[20:-20]
        np.testing.assert_allclose(ground[:, 0], .05, atol=.001)
        np.testing.assert_allclose(ground[:, 1], .02 / 1.03, atol=.001)
        np.testing.assert_allclose(ground[:, 2], 1 + 900 * .01 * .05 / gt.G, atol=.003)

    def test_slow_circles_recover_steering_despite_different_rolling_radii(self):
        # The front wheels trace concentric circles around a point on the rear axle line.
        length, track = gt.FIXED["wheelbase"], gt.FIXED["track"][0]
        for direction in (1, -1):
            radius, ratio = 18., 14.6

            def measured(side, scale):
                distance = np.hypot(radius + side * direction * track / 2, length)
                return np.repeat([15., 4 * distance / radius], 100) * scale * 3.6

            angle = direction * ratio * np.arctan(length / radius)
            s = dict(t=np.arange(200) / 50, v=np.repeat([15., 4.], 100),
                     steer=np.repeat([0., angle], 100), brake=np.zeros(200),
                     wheel_speed_fl_kmh=measured(1, .98), wheel_speed_fr_kmh=measured(-1, 1.01))
            self.assertAlmostEqual(steering_ratio(s), ratio)
            self.assertIsNone(steering_ratio(s | {"brake": np.ones(200)}))
            self.assertIsNone(steering_ratio(s | {"steer": -s["steer"]}))

    def test_gear_requests_stay_in_the_shift_gap_and_leave_starts_alone(self):
        # Neutral before launch, a missed reading, a brief upshift, a long downshift and a stop.
        logged = np.r_[0, 0, 2, 0, 2, 0, 0, 3, np.zeros(100), 2, 0]
        request = gt.shift_requests(logged, .02)
        np.testing.assert_array_equal(request[:8], [0, 0, 2, 0, 2, 3, 3, 3])
        self.assertEqual(request[8], 0)
        self.assertEqual(request[-3], 2)
        self.assertEqual(request[-1], 0)
        self.assertTrue(np.all(logged[8:-2] == 0))

    def test_gear_delay_uses_continuous_synchronisation_after_a_false_match(self):
        # The revs cross the new gear's speed during the blip, then settle later.
        gear = np.repeat([3, 0, 2], [100, 50, 100])
        speed = np.linspace(95, 75, len(gear))
        shaft = speed * 35
        second, third = gt.FIXED["gears"]["gear_ratios"][1:3]
        rpm = shaft * np.where((gear == 3) | (np.arange(len(gear)) == 119), third, second)
        s = dict(t=np.arange(len(gear)) / 50, v=speed / 3.6, gear=gear, engine_rpm=rpm,
                 wheel_speed_rl_kmh=speed - 2, wheel_speed_rr_kmh=speed + 2)
        (direction, elapsed), = gear_delays(s)
        self.assertEqual(direction, -1)
        self.assertAlmostEqual(elapsed, .6)

    def test_phase_score_counts_the_error_after_a_simulated_spin(self):
        t = np.arange(100) / 50
        s = dict(t=t, v=np.full_like(t, 20), steer=np.full_like(t, .35), yaw=np.full_like(t, .5),
                 lat=np.ones_like(t), throttle=np.ones_like(t), brake=np.zeros_like(t))
        prediction = s["yaw"].copy()
        prediction[50:] = 0
        scores = gt.phases([s], [prediction])
        self.assertEqual(len(scores), 2)
        for error in scores.values():
            self.assertAlmostEqual(error, 100 / np.sqrt(2))

    def test_tpms_temperature_update_cannot_hide_a_stale_fill(self):
        from gt86_heat import first_refresh

        t = np.array([0., 1., 5., 12., 25.])
        lap, valve, bar = np.zeros(5), np.array([12., 12., 13., 13., 14.]), np.full(5, 2.)
        self.assertTrue(np.isinf(first_refresh(t, bar, np.ones(5), lap)))
        self.assertEqual(first_refresh(t, bar, valve, lap), 5.)
        bar[3:] -= .03
        self.assertEqual(first_refresh(t, bar, valve, lap), 5.)
        bar[3:] -= .3
        self.assertEqual(first_refresh(t, bar, valve, lap), 12.)
        lap[3:] = 1.
        self.assertEqual(first_refresh(t, bar, valve, lap), 5.)

    def test_exit_cooling_requires_a_full_unbraked_straight_after_a_turn(self):
        from gt86_trials import exits

        lat = np.zeros(430)
        lat[100:195] = -.95
        s = dict(lat=lat, v=np.full_like(lat, 28.), brake=np.zeros_like(lat))
        self.assertEqual(list(exits(s)), [slice(195, 395)])
        s["brake"][300] = .2
        self.assertEqual(list(exits(s)), [])
        s["brake"][:] = 0.
        s["lat"][:] = 0.
        self.assertEqual(list(exits(s)), [])

    def test_comparisons_require_a_common_stint_after_resets(self):
        import gt86_heat as heat

        a, b = np.zeros(60001), np.zeros(60001)
        a[30000] = 2.
        b[15000] = 3.
        self.assertEqual(heat.stint({"stopped": a}, {"stopped": b}), slice(30001, 60001))
        b[59999] = 1.
        self.assertIsNone(heat.stint({"stopped": a}, {"stopped": b}))

    def test_pressure_rise_compares_absolute_values_and_skips_standing_samples(self):
        import gt86_heat as heat

        bar = np.r_[0., np.full(500, 3.), np.full(500, 3.3)]
        span = slice(1, len(bar))
        self.assertAlmostEqual(heat.pressure_rise({"bar_fl": bar - .01325}, "fl", span), 10.)
        gauge = 100 * (bar - 1.01325)
        self.assertAlmostEqual(heat.pressure_rise({"kpa_fl": gauge}, "fl", span), 10.)

    def test_gas_reference_can_reproduce_fuji_departure_without_preheating_the_tread(self):
        if not gt.REPLAY.exists():
            self.skipTest("build the release replay example first")
        # Fuji a3716 reports a 2.0 bar target at 45 °C and 1.69–1.72 bar on leaving the pits.
        t = np.arange(0., 1., .02)
        s = dict(id="fuji", t=t, v=np.full_like(t, 12.), gear=np.full_like(t, 2),
                 throttle=np.zeros_like(t), brake=np.zeros_like(t), steer=np.zeros_like(t),
                 conditions=dict(air=10, road=15, start=11.75))
        run, = gt.track_drive([s], gt.calibrated({}), inflation="carcass", gas_ref=45)
        for w in gt.WHEELS:
            self.assertAlmostEqual(run["kpa_" + w][1], 169., delta=3.)
            self.assertAlmostEqual(run["tread_" + w][1], 11.75, delta=1.)

    def test_replay_can_hold_or_heat_the_same_measured_fill_on_each_wheel(self):
        if not gt.REPLAY.exists():
            self.skipTest("build the release replay example first")
        t = np.arange(0., 25., .02)
        fills = dict(zip(gt.WHEELS, (174., 187., 168., 159.)))
        conditions = dict(air=18, road=25, start=23) | {"fill_" + w: kpa for w, kpa in fills.items()}
        s = dict(id="pressure", t=t, v=np.full_like(t, 22.), gear=np.full_like(t, 3),
                 throttle=np.full_like(t, .1), brake=np.zeros_like(t),
                 steer=np.radians(26.) * np.clip((t-1)/2, 0, 1), conditions=conditions)
        held, = gt.track_drive([s], gt.calibrated({}), inflation="start")
        varying, = gt.track_drive([s], gt.calibrated({}), inflation="carcass")
        self.assertFalse(varying["stopped"][1:].any())
        for w, kpa in fills.items():
            pressure = "kpa_" + w
            np.testing.assert_allclose(held[pressure][1:], kpa, atol=.01)
            self.assertAlmostEqual(varying[pressure][1], kpa, delta=.02)
            self.assertGreater(varying[pressure][-1], kpa)
