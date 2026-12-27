## Warnings of `describe`

The `warnings` list tells what looks wrong now. Each item has a `code`:

| `code` | What it means |
| --- | --- |
| `left_world` | a `Body` left the world and was turned off |
| `walker_off_camera` | a `Walker` out of frame |
| `overlap` | the two objects of `ids` are inside each other, `depth` meters. One of them has to be a `Body` or `Walker`; `Sensor` does not count. Look before the first step, when more than 1 cm already counts: later physics separates the bodies, and only what exceeds 20 cm shows |
| `text_overlap`, `text_shrunk`, `text_not_drawable` | texts over each other, text shrunk to fit, a letter the font does not have |
| `model_ignored` | the model file has features the engine does not show. Comes once per loaded model; `model` is its position in `models` of `query` |
| `memory_high` | the loaded files exceed 1 GB; `bytes` tells how much of each kind. Load with `model_file` and `sound_file` and `unload` what is not in use |
| `no_color` | the object has no `Color` |
| `no_position`, `no_collider` | `Pos` is missing, or `Collider` on something with physics |
| `no_role` | `Collider` without `Body`, `Walker`, `Solid` or `Sensor` |
| `no_solid` | `Carry` without `Solid` |
| `mesh_body` | a mesh `Collider` on a `Body` or `Walker` |
| `bad_joint` | a `Joint` that is not valid; `why` tells the reason |
| `bad_gravity` | the world's `gravity` has an unusable number |
| `no_owner`, `attach_cycle`, `attached_physics` | `Attach` to an object that does not exist, in a circle, or on something with `Body` or `Walker` |
| `bad_value` | an unusable number: mass or size 0 or negative, `NaN`. The object stays out of physics, or the `Walker` does not walk |
| `conflict` | two pieces that fight in `parts`; the one in `used` wins |
| `tilted_walker` | a `Walker` with `Rotation` in X or Z: the shape lies down |
| `no_walker`, `no_path` | `Follow` without `Walker`, or without a path |
| `no_light`, `light_off` | nothing lights the scene; a `Light` with `range` 0 |
| `bad_camera` | no camera (`fov_degrees` and `span` 0, as the world is born), angle outside 0 to 180 or negative `span` |
| `text_off_screen` | text position outside 0 to 1 |
| `no_clip`, `no_model` | a clip the model does not have (`has` lists the ones it has); invalid `asset` |
| `no_bone` | a `Layer` on a bone the model does not have; `has` lists up to 64 of the ones it has |
| `not_registered` | a component without `register`: it is missing from `query` and from the saved game |

In `describe`, `hidden_by` says that another object is in the way of the whole of this one, even with `view` `inside`; `partly_hidden_by`, of only a part. Both come from a few points of it, and only what has collision hides.

`bad_effect`: the pass `pass` of `World::passes` does not compile and is not drawn; `error` brings the shader error.

`effects_off`: the game turned on an effect without the `effects` feature, and none of it is drawn.

`no_effect`: `what` is on and does not change the image; `needs` says what it needs. When it is about objects, `ids` brings up to 5 of them and `total` how many there are. `set` also answers with it. Turn on what is missing or remove the option.

In `model_ignored`, `ignored` brings `second_uv`, `nearest_filter`, `morph_targets`, `more_than_4_joints`, `cameras` or the name of a glTF extension.
