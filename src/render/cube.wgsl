// A full-screen studio floor followed by six outward-facing quads.
// The camera orbits the origin at a fixed radius, one step per submitted frame.
@group(0) @binding(0) var panel: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;

struct Vertex {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
    @location(1) normal: vec3f,
    @location(2) ray: vec3f,
    @location(3) eye: vec3f,
}

@vertex fn vs(@builtin(vertex_index) i: u32, @builtin(instance_index) frame: u32) -> Vertex {
    let yaw = 0.58 + f32(frame) * 0.005;
    let eye = vec3f(5.4 * sin(yaw), 3.1, 5.4 * cos(yaw));
    let forward = normalize(-eye);
    let right = normalize(cross(forward, vec3f(0,1,0)));
    let up = cross(right, forward);
    // Vertical field of view 40 degrees, fixed 3:2 viewport.
    let extent = vec2f(1.5,1.0) * tan(radians(20.0));
    if i < 3u {
        let p = array(vec2f(-1,-1),vec2f(3,-1),vec2f(-1,3))[i];
        let ray = forward + right*p.x*extent.x + up*p.y*extent.y;
        return Vertex(vec4f(p,0.999,1), vec2f(0), vec3f(0), ray, eye);
    }

    let face = (i - 3u) / 6u;
    let n = array(vec3f(1,0,0),vec3f(-1,0,0),vec3f(0,1,0),
                  vec3f(0,-1,0),vec3f(0,0,1),vec3f(0,0,-1))[face];
    let axis = select(vec3f(0,1,0),vec3f(0,0,-1),abs(n.y)>0.5);
    let u = cross(axis,n);
    let v = cross(n,u);
    let corner = array(vec2f(-1,-1),vec2f(1,-1),vec2f(1,1),
                       vec2f(-1,-1),vec2f(1,1),vec2f(-1,1))[(i-3u)%6u];
    let delta = n + corner.x*u + corner.y*v - eye;
    let z = dot(delta,forward);
    let clip = vec4f(vec2f(dot(delta,right),dot(delta,up))/extent,z-0.1,z);
    return Vertex(clip,corner*0.5+0.5,n,delta,eye);
}

@fragment fn fs(in: Vertex) -> @location(0) vec4f {
    if dot(in.normal,in.normal) < 0.5 {
        let p = (in.eye - in.ray*((in.eye.y+1.0)/in.ray.y)).xz;
        let r = length(p);
        let distance = abs(fract(p+0.5)-0.5);
        let grid = 1.0-smoothstep(0.0,0.015,min(distance.x,distance.y));
        let light = exp(-0.055*r*r);
        // Soft contact shadow plus an offset footprint along the key light.
        let gap = max(abs(p)-vec2f(1.0),vec2f(0.0));
        let footprint = max(abs(p-vec2f(0.46,-0.56))-vec2f(1.0),vec2f(0.0));
        let shadow = 0.52*exp(-5.0*length(gap)) + 0.48*exp(-6.0*dot(footprint,footprint));
        let floor = vec3f(0.045,0.074,0.12) + light*vec3f(0.14,0.21,0.26);
        return vec4f((floor + grid*light*0.08)*(1.0-0.9*shadow),1);
    }
    let color = textureSampleLevel(panel,linear_sampler,in.uv,0.0).rgb;
    let key = normalize(vec3f(-0.5,1.0,0.65));
    let shade = 0.66 + 0.46*dot(in.normal,key);
    let edge = min(in.uv,1.0-in.uv);
    let rim = 1.0-smoothstep(0.0,0.012,min(edge.x,edge.y));
    return vec4f(color*shade + rim*0.24,1);
}
