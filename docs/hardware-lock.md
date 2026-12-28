# Hardware lock (wheel rotation lock)

Sets a supported steering wheel's physical lock-to-lock rotation to match the selected Steering rotation (including per-car), so the wheel stops at the car's lock.

## Where to set it

Launcher → **Controls** → **Steering and pedals**:

- **Steering rotation** — the target angle (`Wheel as it is` / `Same for every car` / `Each car's own, up to …°`).
- **Lock stop** — how the target is applied:
  - **Wheel stops itself** — writes the Linux wheel-driver `range` (sysfs). Linux only, for wheels whose driver exposes `range`.
  - **Soft lock** — software scaling/pushback; enter the wheel's physical rotation as set in its own software (common on Windows/macOS).
  - **Hardware lock** (Windows) — sets the wheel's physical rotation through the device. Uses the Steering rotation target (per-car resolved).

For Hardware lock, bind a steering wheel axis first. The launcher applies when you change the setting; the viewer applies at drive start. If hardware lock fails, the viewer falls back to the normal rotation/soft-lock path.

## Supported wheels (hardware lock)

Matched by USB vendor/product.

Logitech (Logitech Steering Wheel SDK, 40–900°):
- G25, G27, Driving Force GT, G29, G920, G923 (incl. Xbox/PS variants by PID)

Thrustmaster (HID command, 40–1080°):
- T500RS, T150, T300RS, T-GT, TX, TMX
- TS-XW Racer, TS-PC Racer, TSPC Racer (Advanced Mode)
- F1, Ferrari F1 Advanced, Ferrari F1 Advanced 2, Ferrari F1 TS-PC Racer

Other HID devices:
- SimuCUBE (40–65535°)
- Open FFBoard (40–32767°)
- InnerTesting wheel bases (40–2520°)

## Notes

- Hardware lock is currently available on Windows. On Linux, use **Wheel stops itself** (sysfs) for supported wheel drivers.
- If a device is not supported or not found, no hardware lock is applied and the existing rotation/soft-lock behavior is used.
- Soft lock remains the fallback when a wheel's physical rotation can't be changed by the driver/device.