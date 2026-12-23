# Stances

`stand.bvh`: a relaxed standing pose, 25 frames (0.4 to 0.6 seconds) cut from the CMU Graphics Lab Motion Capture
Database, subject 82, trial 08 (mocap.cs.cmu.edu), in the cgspeed BVH conversion. The database's terms: the data
is free to use, including commercially; crediting the lab is asked ("The data used in this project was obtained
from mocap.cs.cmu.edu. The database was created with funding from NSF EIA-0196217.").

The character creator stands its model in this pose (middle frame, turned -90 degrees to face forward).

`strides.json`: a looping walk (33 frames, clip 02_01) and run (21 frames, 09_01) from the same database, as the way
each limb points in every frame (left +x, up +y, ahead +z), used by `hearth_game::hero`. Prepared for Hearth Forge.
