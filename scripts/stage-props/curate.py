"""Write a Belgian Ardennes selection next to an existing track-maker index."""

import json
import sys
from pathlib import Path

# Keep regional selection separate from provenance and collision metadata.
SETTINGS = {
    "Road": "be_chevron_left be_chevron_right be_bends be_concrete_pole be_rail be_blocks",
    "Farmyard": "farm_tractor farm_trailer farm_tank local_gilet local_jacket",
    "Pasture": "hedge_hawthorn hedge_hazel hedge_beech hedge_blackthorn farm_cow farm_calf farm_grazer farm_red farm_feeder be_wire be_stile field_wall spring_trough pasture_gate pasture_rails buttercup dock",
    "Forest": "spruce_young spruce_edge spruce_stand spruce_old stand_fir stand_mixed stand_leaf stand_pine scrub_fir scrub_fern scrub_thorn scrub_nettle be_logs_a be_logs_b forest_stack forest_table bracken foxglove",
    "Village": "village_stop brick_mailbox power_cabinet",
    "Event": "fan_wave marshal_orange be_exclusion be_closure crowd_rail tyre_bundle works_barrier",
    "Verge": "sward_fine sward_hay sward_bloom sward_rush red_fescue dry_bent oxeye cocksfoot hairgrass rush yarrow nettle",
}
SETTING = {
    "rerbr/" + slug: group
    for group, slugs in SETTINGS.items()
    for slug in slugs.split()
}
LOCAL = {
    "Forest": "polyhaven/dead_tree_trunk polyhaven/dead_tree_trunk_02 polyhaven/dry_branches_medium_01 polyhaven/tree_stump_01 polyhaven/tree_stump_02 polyhaven/rock_face_01 sketchfab/log_pile_game_ready_2k_pbr",
    "Village": "polyhaven/painted_wooden_bench polyhaven/wooden_picnic_table",
    "Pasture": "sketchfab/hay_bales",
    "Road": "sketchfab/guardrail_and_terminal polyhaven/concrete_road_barrier_02",
}
SETTING.update(
    {
        f"rerbr/tree_{key}_{i}": "Forest"
        for key in ("oak", "beech", "birch", "alder", "hornbeam", "snag")
        for i in range(1, 4)
    }
)
SETTING.update({key: group for group, keys in LOCAL.items() for key in keys.split()})


def curate(root):
    index = json.loads((root / "props-index.json").read_text())
    if index["version"] != 1:
        raise ValueError("Expected version 1 model index")
    index["models"] = [r for r in index["models"] if r["id"] in SETTING]
    (root / "props-belgium.json").write_text(
        json.dumps(index, indent=2, ensure_ascii=False) + "\n"
    )


if __name__ == "__main__":
    curate(Path(sys.argv[1]))
