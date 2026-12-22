# ReRBR's tyre model

Choose **Settings > General > Physics > Experimental (Physical)** to drive ReRBR's car with its own tyre model
(the physical car's tyres; NGP 7's model runs with NGP 7 selected).

It is a brush model, the textbook physical tyre (Pacejka, *Tyre and Vehicle Dynamics*): the tread is a row of bristles
that stick to the road at the front of the contact patch and slide at the rear. On hard surfaces it takes the place of
NGP's sliding model, fitted at load to give NGP's peak forces and a cornering stiffness 1.3 times NGP's, with grip
that falls as the tyre slides faster and one friction limit shared by braking and cornering. On gravel and snow the
same tyre keeps its grip as it slides, and a locked wheel builds a berm of loose material ahead of it that brakes it
harder than rolling, as measured on gravel. On snow the peak grip is NGP's. On gravel it is 1.06 of NGP's sideways
and 0.9 of it along the wheel, both lower on deep loose gravel, set on the 2017-21 World Rally Cars' telemetry and
on test drives.

The catalogue gives each car the tyre type for its surface and size on the road (see
[notes/tyre-catalogue.md](../notes/tyre-catalogue.md)); the evidence behind the numbers is in
[notes/tyre-evidence.md](../notes/tyre-evidence.md), the results in
[notes/physical-realism.md](../notes/physical-realism.md). The code is in `crates/rerbr-tyre-model`.
