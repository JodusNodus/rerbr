"""GT86 replay checks with synthetic inputs. The driving check needs the release replay example."""
import unittest

import numpy as np

import gt86_replay as gt


class ReplayTest(unittest.TestCase):
    @unittest.skipUnless(gt.REPLAY.exists(), "build the release replay example first")
    def test_suspension_roll_stays_constant_as_the_car_circles(self):
        t = np.arange(0., 30., .02)
        circle = dict(id="circle", t=t, v=t*0+25, gear=t*0+3, throttle=t*0+.09, brake=t*0,
                      steer=np.radians(30) * np.clip((t-3)/3, 0, 1))
        drive, = gt.run([circle], {})
        steady = t > 12
        self.assertFalse(drive["stopped"][steady].any())
        self.assertGreater(np.trapezoid(drive["yaw_rate"][steady], t[steady]), np.pi)
        for axle in ("front", "rear"):
            roll = np.degrees(drive["roll_" + axle][steady])
            self.assertGreater(roll.mean(), 0.3)
            self.assertLess(np.ptp(roll), 0.05)
