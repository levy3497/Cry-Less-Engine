// Scene format shared by the MCP tools and docs/referencia/cena.schema.json.
import { z } from "zod";

export const id = z.string().regex(/^[A-Za-z0-9_-]{1,64}$/);
export const vec = z.array(z.number()).length(3);
export const camera = z.strictObject({ position: vec, target: vec, fov_y_degrees: z.number() });
// Omitted: position and rotation 0, scale 1. In an edit, omitted keeps the current value.
export const transform = z.strictObject({ position: vec.optional(), rotation_degrees: vec.optional(), scale: vec.optional() });
export const object = z.strictObject({
  id, mesh: id.optional(), model: id.optional(), material: z.enum(["panel","fur_shell","fur_cards"]).optional(), transform: transform.optional(),
});
const pair=z.array(z.number()).length(2);
const colliderShape=z.discriminatedUnion("type",[
  z.strictObject({type:z.literal("box"),half_extents_m:vec}),
  z.strictObject({type:z.literal("sphere"),radius_m:z.number()}),
  z.strictObject({type:z.literal("capsule"),radius_m:z.number(),half_height_m:z.number()})
]);
const rgb=z.array(z.int().min(0).max(255)).length(3);
const space=z.enum(["uv","world_xz","world_vertical"]);
const layer=z.discriminatedUnion("type",[
 z.strictObject({type:z.literal("checker"),scale:pair,factor:z.number()}),
 z.strictObject({type:z.literal("band"),space,axis:z.int().min(0).max(1),center:z.number(),half_width:z.number(),mirrored:z.boolean().optional(),rgb}),
 z.strictObject({type:z.literal("rect"),space,scale:pair.optional(),repeat:z.array(z.boolean()).length(2).optional(),min:pair,max:pair,clip:z.array(pair).length(2).nullish(),normal_y_max:z.number().optional(),gap_x:z.number().optional(),rgb,gradient_to:rgb.nullish(),unlit:z.boolean().optional()}),
 z.strictObject({type:z.literal("side"),axis:z.int().min(0).max(2),threshold:z.number(),positive_rgb:rgb,negative_rgb:rgb}),
 z.strictObject({type:z.literal("edges"),space,scale:pair,lower_y:z.number(),uv_margin:z.number(),factor:z.number(),affect_unlit:z.boolean().optional()}),
 z.strictObject({type:z.literal("grid"),space,scale:pair,absolute:z.array(z.boolean()).length(2).optional(),width:pair,rgb})
]);
const model = z.strictObject({
  mesh: id.optional(), finish: id.optional(),
  collider: z.strictObject({kind:z.enum(["static","dynamic","sensor"]),shape:colliderShape,mass_kg:z.number().min(0.1).max(1000).optional(),friction:z.number().min(0).max(2).optional(),restitution:z.number().min(0).max(1).optional(),offset_m:vec.optional(),group:z.int().min(0).max(4294967295).optional(),mask:z.int().min(0).max(4294967295).optional()}).optional(),
});
export const state = z.strictObject({
  models: z.record(id, model).optional(),
  physics:z.strictObject({triggers:z.array(z.strictObject({sensor:id,by:z.array(id).max(32).optional(),signal:id.optional(),action:id.optional(),exit:id.optional()})).max(32).optional(),patrols:z.array(z.strictObject({entity:id,to:z.array(vec).min(1).max(16),speed_m_s:z.number().min(0.001).max(600)})).max(16).optional(),actor:id,camera_follow:z.boolean().optional(),speed_m_s:z.number().min(0.001).max(600),gravity_m_s2:z.number().min(0.1).max(100).optional(),jump_m_s:z.number().min(0.1).max(100).optional(),diagonal:z.boolean().optional(),colliders:z.array(z.strictObject({entity:id,kind:z.enum(["static","kinematic","sensor","dynamic"]),mass_kg:z.number().min(0.1).max(1000).optional(),friction:z.number().min(0).max(2).optional(),restitution:z.number().min(0).max(1).optional(),
    shape:colliderShape,offset_m:vec.optional(),enabled:z.boolean().optional(),group:z.int().min(0).max(4294967295).optional(),mask:z.int().min(0).max(4294967295).optional()
  })).max(32).optional()}).optional(),
  environment: z.strictObject({
    floor: z.boolean(),
    palette: z.record(id, z.strictObject({
      layers:z.array(layer).max(4).optional(),unlit:z.boolean().optional(),checker:z.boolean().optional(), rgb: z.array(z.int().min(0).max(255)).length(3), cast:z.boolean().optional(), receive:z.boolean().optional()
    })).optional(),
    assignments: z.record(id, id).optional(),
  }).optional(),
  resources: z.array(z.strictObject({mesh:id,asset:id,primitive:z.int().nonnegative(),version:z.int().positive(),sha256:z.string().regex(/^[0-9a-f]{64}$/)})).optional(),
  playback:z.record(id,z.strictObject({clip:z.union([z.int().min(0).max(15),z.string().min(1).max(64)]),mode:z.enum(["once","loop","ping_pong","rest"]).optional(),phase_ticks:z.int().min(0).max(4294967295),rate:z.number().min(0).max(16)})).optional(),
  program: z.strictObject({
    actions: z.record(id, z.strictObject({
      cue:id.optional(), requires: id.optional(), signal: id.optional(), at_least: z.tuple([id,z.int().min(0).max(1000000)]).optional(), equals: z.tuple([id,z.int().min(0).max(1000000)]).optional(), below: z.tuple([id,z.int().min(0).max(1000000)]).optional(), otherwise: id.optional(), cancel: id.optional(), after: z.tuple([z.int().min(1).max(216000),id]).optional(), add: z.tuple([id,z.int().min(-1000000).max(1000000)]).optional(), remove: z.array(id).max(64).optional(), create: z.array(id).max(64).optional(), scene: id.optional(), material:z.tuple([id,id]).optional(), move_to: z.tuple([id,vec]).optional(), impulse: z.tuple([id,vec]).optional(), control: id.optional(),
      camera: camera.optional(), camera_blend: z.int().min(1).max(3600).optional(), save: id.optional(), play: z.strictObject({entity:id,clip:z.union([z.int().min(0).max(15),z.string().min(1).max(64)]),mode:z.enum(["once","loop","ping_pong","rest"]).optional(),rate:z.number().min(0).max(16).optional(),blend:z.int().min(1).max(600).optional()}).optional(), outcome: z.enum(["success","failure","duration"]).optional(),
    })),
    timeline: z.array(z.strictObject({tick:z.int().positive(),action:id})).max(256).optional(),
    texts: z.array(z.strictObject({text:z.string().min(1).max(64),position:z.array(z.number().min(0).max(1)).length(2),size:z.int().min(1).max(8).optional(),color:z.array(z.int().min(0).max(255)).length(3).optional(),from:z.int().nonnegative().optional(),until:z.int().positive().optional(),signal:id.optional(),saved:id.optional(),outcome:z.enum(["success","failure","duration"]).optional()})).max(32).optional(),
    bindings: z.record(id,id).optional(), sensors:z.array(id).optional(), counters:z.record(id,z.int().min(0).max(1000000)).optional(), absent:z.array(id).max(64).optional(),
    title:z.string().max(128).optional(), duration:z.int().positive().optional(),
  }).optional(),
  id,
  camera,
  color_space: z.enum(["srgb","linear"]).optional(),
  sun: z.strictObject({ direction: vec, color: vec, intensity: z.number(), shadows: z.boolean().optional() }).optional(),
  ambient: vec.optional(), lights: z.array(z.strictObject({ position: vec, color: vec, intensity: z.number().min(0).max(100), range: z.number().positive().max(1000) })).max(4).optional(),
  meshes: z.array(z.strictObject({
    id, triangles: z.union([
      z.array(z.array(vec).length(3)).min(1),
      z.string().max(65536),
    ]).optional(),
    box: vec.optional(), plane: z.array(z.number()).length(2).optional(), sphere: z.number().optional(),
    segments: z.int().min(3).max(64).optional(), center: vec.optional(),
  })).optional(),
  objects: z.array(object),
});

// A scene-NAME.json file in a project.
export const sceneFile = z.strictObject({ schema: z.literal(2), project_id: id, state,
  model: z.strictObject({ id, version: z.int().positive(), sha256: z.string().regex(/^[0-9a-f]{64}$/) }).optional() });
