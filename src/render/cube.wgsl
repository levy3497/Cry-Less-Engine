// A full-screen studio floor followed by six outward-facing quads.
struct ObjectData {
    position: vec4f,
    angles: vec4f,
    size: vec4f,
}
struct SceneData {
    eye_fov: vec4f,
    target_count: vec4f,
    projection: vec4f,
    floor_light: vec4f,
    objects: array<ObjectData>,
}
@group(0) @binding(2) var<storage, read> scene: SceneData;

struct Lighting {
    direction: vec4f,
    color: vec4f,
    bounds: vec4f,
}
fn lighting() -> Lighting {
    let tail = scene.objects[u32(scene.target_count.w)];
    return Lighting(tail.position, tail.angles, tail.size);
}

fn rotate(p: vec3f, angles: vec3f) -> vec3f {
    let c = cos(angles);
    let s = sin(angles);
    let a = vec3f(p.x, c.x*p.y-s.x*p.z, s.x*p.y+c.x*p.z);
    let b = vec3f(c.y*a.x+s.y*a.z, a.y, -s.y*a.x+c.y*a.z);
    return vec3f(c.z*b.x-s.z*b.y, s.z*b.x+c.z*b.y, b.z);
}
@group(0) @binding(0) var panel: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;

struct Vertex {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
    @location(1) normal: vec3f,
    @location(2) ray: vec3f,
    @location(3) eye: vec3f,
    @location(4) @interpolate(flat) style: f32,
    @location(5) base_color: vec4f,
    @location(6) @interpolate(flat) finish: u32,
}

@group(0) @binding(3) var<storage, read> positions: array<vec4f>;

@group(0) @binding(4) var shadow_map: texture_depth_2d;
// Four words per slot (offset, width, height, unused), then RGBA8 texels.
@group(0) @binding(6) var<storage, read> texels: array<u32>;

// Bilinear and repeating. Stored sRGB bytes reach the Unorm target unchanged,
// so the lighting below works in the same space as the other colors.
fn base_texture(slot: u32, uv: vec2f) -> vec3f {
    let offset = texels[4u*slot];
    let size = vec2i(i32(texels[4u*slot+1u]), i32(texels[4u*slot+2u]));
    let at = fract(uv)*vec2f(size) - 0.5;
    let low = vec2i(floor(at));
    let t = fract(at);
    var samples: array<vec3f,4>;
    for (var i=0; i<4; i++) {
        let p = (low + vec2i(i&1, i>>1) + size) % size;
        samples[i] = unpack4x8unorm(texels[offset + u32(p.y*size.x + p.x)]).rgb;
    }
    return mix(mix(samples[0],samples[1],t.x), mix(samples[2],samples[3],t.x), t.y);
}

fn light_clip(world: vec3f) -> vec4f {
    let dir = normalize(lighting().direction.xyz);
    let axis = select(vec3f(0,1,0), vec3f(1,0,0), abs(dir.y) > 0.99);
    let right = normalize(cross(dir, axis));
    let up = cross(right, dir);
    let p = (world - lighting().bounds.xyz) / lighting().bounds.w;
    return vec4f(dot(p,right), dot(p,up), 0.5 + 0.5*dot(p,dir), 1.0);
}

fn occluded(world: vec3f) -> f32 {
    let clip = light_clip(world);
    if any(abs(clip.xy) >= vec2f(1.0)) || clip.z < 0.0 || clip.z > 1.0 { return 0.0; }
    let uv = clip.xy * vec2f(0.5,-0.5) + 0.5;
    let pixel = vec2i(uv * vec2f(textureDimensions(shadow_map)));
    return select(0.0, 1.0, clip.z > textureLoad(shadow_map, pixel, 0) + 0.0005);
}

@vertex fn depth_vs(@builtin(vertex_index) i: u32, @builtin(instance_index) instance: u32) -> Vertex {
    var v = vertex_data(i, instance);
    v.pos = light_clip(v.eye + v.ray);
    if !material_casts(v.finish,v.style) { v.pos = vec4f(0,0,2,1); }
    return v;
}

@fragment fn depth_fs(in: Vertex) {
    if !covered(in.style,in.uv) { discard; }
}

fn covered(style: f32, uv: vec2f) -> bool {
    if style < 5.0 || style > 8.0 { return true; }
    if style == 8.0 { return abs(uv.x) <= 1.0-uv.y; }
    let cell = floor(uv*91.0);
    let grain = fract(52.982 * fract(dot(cell,vec2f(0.06711,0.005837))));
    return grain >= 0.34 + (style-5.0)*0.24;
}

@vertex fn vs(@builtin(vertex_index) i: u32, @builtin(instance_index) instance: u32) -> Vertex {
    return vertex_data(i, instance);
}

fn vertex_data(i: u32, instance: u32) -> Vertex {
    let eye = scene.eye_fov.xyz;
    let forward = normalize(scene.target_count.xyz-eye);
    let right = normalize(cross(forward, vec3f(0,1,0)));
    let up = cross(right, forward);
    let extent = vec2f(scene.projection.x,1.0) * tan(radians(scene.eye_fov.w*0.5));
    if instance != 0u {
        let stride = arrayLength(&scene.objects);
        let layer = instance / stride;
        let obj = scene.objects[instance % stride - 1u];
        let index = select(i, i/6u, layer == 4u);
        var base_color = vec4f(0.0);
        var n: vec3f;
        var uv: vec2f;
        var position: vec3f;
        if scene.projection.z > 0.0 {
            let a = positions[3u*index];
            let b = positions[3u*index+1u];
            base_color = positions[3u*index+2u];
            position = a.xyz;
            n = b.xyz;
            uv = vec2f(a.w,b.w);
        } else {
            let first = i - i%3u;
            n = vec3f(positions[first].w, positions[first+1u].w, positions[first+2u].w);
            position = positions[i].xyz;
            uv = array(vec2f(0,0),vec2f(1,0),vec2f(0.5,1))[i%3u];
        }
        let normal = normalize(n / obj.size.xyz);
        // Coat layers replace the UV, so they keep only the tint.
        if layer > 0u { base_color.w = min(base_color.w, 1.0); }
        var local = position * obj.size.xyz;
        var style = obj.angles.w;
        if layer > 0u {
            style = 4.0 + f32(layer);
            if layer == 4u {
                uv = array(vec2f(-1,0),vec2f(1,0),vec2f(-1,1),vec2f(-1,1),vec2f(1,0),vec2f(1,1))[i%6u];
                let axis = select(vec3f(0,1,0), vec3f(1,0,0), abs(normal.y)>0.95);
                local += normal*uv.y*0.045 + normalize(cross(normal,axis))*uv.x*0.018;
            } else {
                uv = n.xy + n.zz*vec2f(0.21,0.73);
                local += normal * (0.015*f32(layer));
            }
        }
        let delta = rotate(local,obj.angles.xyz) + obj.position.xyz - eye;
        let z = dot(delta,forward);
        let clip = vec4f(vec2f(dot(delta,right),dot(delta,up))/extent,z-0.1,z);
        return Vertex(clip,uv,rotate(normal,obj.angles.xyz),delta,eye,style,base_color,bitcast<u32>(obj.size.w));
    }
    if i < 3u {
        let p = array(vec2f(-1,-1),vec2f(3,-1),vec2f(-1,3))[i];
        let ray = forward + right*p.x*extent.x + up*p.y*extent.y;
        return Vertex(vec4f(p,1,1), vec2f(0), vec3f(0), ray, eye, 0.0,vec4f(0.0),0u);
    }

    let obj = scene.objects[(i-3u)/36u];
    let face = ((i - 3u) / 6u) % 6u;
    let n = array(vec3f(1,0,0),vec3f(-1,0,0),vec3f(0,1,0),
                  vec3f(0,-1,0),vec3f(0,0,1),vec3f(0,0,-1))[face];
    let axis = select(vec3f(0,1,0),vec3f(0,0,-1),abs(n.y)>0.5);
    let u = cross(axis,n);
    let v = cross(n,u);
    let corner = array(vec2f(-1,-1),vec2f(1,-1),vec2f(1,1),
                       vec2f(-1,-1),vec2f(1,1),vec2f(-1,1))[(i-3u)%6u];
    let local = (n + corner.x*u + corner.y*v)*obj.size.xyz;
    let delta = rotate(local,obj.angles.xyz) + obj.position.xyz - eye;
    let z = dot(delta,forward);
    let clip = vec4f(vec2f(dot(delta,right),dot(delta,up))/extent,z-0.1,z);
    return Vertex(clip,corner*0.5+0.5,rotate(n,obj.angles.xyz),delta,eye,obj.angles.w,vec4f(0.0),bitcast<u32>(obj.size.w));
}

@fragment fn fs(in: Vertex) -> @location(0) vec4f {
    if dot(in.normal,in.normal) < 0.5 {
        if scene.projection.w > 0.0 || in.ray.y >= 0.0 || in.eye.y <= -1.0 { return vec4f(0.045,0.074,0.12,1.0); }
        let distance_to_plane = (in.eye.y+1.0)/-in.ray.y;
        let p = (in.eye + in.ray*distance_to_plane).xz;
        let r = length(p);
        let distance = abs(fract(p+0.5)-0.5);
        let grid = 1.0-smoothstep(0.0,0.015,min(distance.x,distance.y));
        let light = exp(-0.055*r*r);
        // Soft contact shadow plus an offset footprint along the key light.
        var shadow = 0.0;
        if lighting().bounds.w > 0.0 && lighting().direction.y < 0.0 && lighting().color.w > 0.0 {
            shadow = 0.8 * occluded(vec3f(p.x,-1.0,p.y));
        } else if lighting().direction.w == 0.0 && scene.target_count.w <= 128.0 {
            for (var j=0u; j<u32(scene.target_count.w); j++) {
                let obj = scene.objects[j];
                // The floor marker does not represent a solid obstacle.
                if !material_casts(bitcast<u32>(obj.size.w),obj.angles.w) || obj.position.w == 0.0 { continue; }
                let d = p-obj.position.xz;
                let gap = max(abs(d)-obj.size.xz,vec2f(0.0));
                let footprint = max(abs(d-vec2f(0.46,-0.56)*obj.size.y)-obj.size.xz,vec2f(0.0));
                let lift = max(0.0,obj.position.y+1.0-obj.size.y);
                shadow = max(shadow, (0.52*exp(-5.0*length(gap)) + 0.48*exp(-6.0*dot(footprint,footprint)))/(1.0+lift));
            }
        }
        let floor = vec3f(0.045,0.074,0.12) + light*vec3f(0.14,0.21,0.26);
        var surface = (floor + grid*light*0.08)*(1.0-0.9*shadow);
        if scene.projection.y > 0.0 {
            let opening = (p - scene.floor_light.xy) / scene.floor_light.zw;
            surface += 0.10 * exp(-dot(opening, opening)) * vec3f(0.80, 0.93, 1.0);
            let side = max(abs(p.x), abs(p.y));
            let boundary = 1.0-smoothstep(0.04,0.085,abs(side-scene.projection.y));
            surface = surface * select(0.38,1.0,side <= scene.projection.y) + boundary*vec3f(0.22,0.36,0.46);
        }
        return vec4f(surface,1);
    }
    // The floor is opaque from above. ray is the interpolated world delta.
    if scene.projection.w == 0.0 && in.eye.y > -1.0 && in.eye.y + in.ray.y < -1.0 { discard; }
    var color = textureSampleLevel(panel,linear_sampler,in.uv,0.0).rgb;
    if in.base_color.w > 0.0 { color = in.base_color.xyz; }
    let slot = u32(in.base_color.w + 0.5);
    if slot >= 2u { color *= base_texture(slot-2u, in.uv); }
    if in.style >= 5.0 && in.style <= 8.0 {
        if !covered(in.style,in.uv) { discard; }
        color *= 1.13;
    }
    let margin = min(min(in.uv.x, 1.0-in.uv.x),min(in.uv.y,1.0-in.uv.y));
    let world = in.eye + in.ray;
    var emission=0.0;
    if material_index(in.finish)==0u {
    switch u32(in.style) {
        case 1u: { color = vec3f(0.22,0.29,0.40); }
        case 2u: { color = select(vec3f(0.29,0.94,0.28),vec3f(0.02,0.49,0.10),margin > 0.065); }
        case 3u: {
            // A bright diamond on the player reads separately from the green goal.
            let diamond = abs(in.uv.x - 0.5) + abs(in.uv.y - 0.5);
            if diamond < 0.31 {
                return vec4f(1.0, 0.74, 0.96, 1.0);
            }
            color = vec3f(0.18, 0.09, 0.42);
        }
        default: {}
    }
    } else {
        let local=material_color(material_index(in.finish),in.uv,world,in.normal);
        color=local.rgb;emission=local.a;
    }
    if lighting().direction.w > 0.0 {
        let diffuse = max(0.0, dot(normalize(in.normal), -normalize(lighting().direction.xyz)));
        var visibility = 1.0;
        if lighting().bounds.w > 0.0 && diffuse > 0.0 && material_receives(in.finish) {
            visibility -= 0.8 * occluded(in.eye + in.ray);
        }
        let irradiance = lighting().color.rgb * lighting().color.w * diffuse * visibility;
        return vec4f(mix(color * (vec3f(0.18) + irradiance),color,emission), 1.0);
    }
    let key = normalize(vec3f(-0.5,1.0,0.65));
    let shade = 0.66 + 0.46*dot(in.normal,key);
    let edge = min(in.uv,1.0-in.uv);
    // The border highlight would paint over the edges of an image.
    let rim = select(1.0-smoothstep(0.0,0.012,min(edge.x,edge.y)), 0.0, slot >= 2u);
    return vec4f(mix(color*shade + rim*0.24,color,emission),1);
}
