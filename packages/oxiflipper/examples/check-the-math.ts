// How to check code of one's own on the device. The module `tests` is only in test builds and on a computer.

import * as math from "oxiflipper/math";
import * as tests from "oxiflipper/tests";

const degrees = (radians: number): number => (radians * 180) / Math.PI;

tests.assert_eq(180, degrees(math.PI));
tests.assert_float_close(45, degrees(math.atan2(1, 1)), 0.0001);
if (!math.isEqual(math.sqrt(2) ** 2, 2, math.EPSILON * 2)) tests.fail("A square root is not what it was");
print("All is well");
