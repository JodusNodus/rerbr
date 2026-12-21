# Kiln Yard

[Open the plan](playground.svg) directly in a browser to highlight a route. Concept 01 is an original
former brickworks and its clay pit. The sheds and two round kilns give you landmarks from the driver's
seat. Start between the sheds facing north. Leave either end of the apron to join the lap, or turn
west for the pads. Free driving needs no finish trigger.

![Kiln Yard plan](playground.svg)

Inside the translated map group, one SVG unit is one metre east or south of the northwest corner.
The grid is 50 m. The 12 m roads are centreline sketches. Round the junctions in the first driving
prototype. Keep the tests level and put any elevation change in the pit.

- **Mixed lap.** Take West Bend northbound. Cross onto gravel at (600, 110) with the car straight,
  sweep around the pit, then slow for the two hairpins at the Hook. Take the long way around the
  gravel fork. Regain tarmac at (600, 390). Reverse the lap to try the same transitions under different loads.
- **Kiln sprint.** Thread the gap between the sheds, turn right around the east shed and circle the
  long warehouse. The open apron leaves space to improvise a figure eight around the kilns.
- **Repeatable runs.** Launch east at x=100 on y=500 (tarmac) or 544 (gravel). Brake at x=600,
  log entry speed, stopping distance and heading change. Reject runs outside the chosen entry speed
  tolerance. Allow 200 m to stop and another 140 m before the turnaround. Reset to compare surfaces.
- **Steady turns.** Drive both directions at 30 and 60 m radius about (140, 130) on gravel and
  (140, 340) on tarmac. Compare steering angle and lateral acceleration at matched speed.

For a first verification pass, fix the car, setup, tyres, conditions and initial state. Record reference
runs per physics profile once the surface boundaries and geometry are stable. Keep the existing flat
pad tests as controls. The new comparison is how the car settles after each surface change.
