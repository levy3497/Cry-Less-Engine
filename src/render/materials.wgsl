struct LayerData {
    coord: vec4f,
    bounds: vec4f,
    clip: vec4f,
    color: vec4f,
    alternate: vec4f,
    params: vec4f,
}
struct MaterialData {
    base: vec4f,
    info: vec4u,
    layers: array<LayerData,4>,
}
@group(0) @binding(5) var<storage,read> local_materials: array<MaterialData>;
fn material_index(finish:u32)->u32 {return finish & 0x00ffffffu;}
fn material_casts(finish:u32,style:f32)->bool {
    let index=material_index(finish);
    if index==0u {return style!=2.0;}
    return local_materials[index].info.x!=0u;
}
fn material_receives(finish:u32)->bool {
    return local_materials[material_index(finish)].info.y!=0u;
}
fn material_coordinates(space:f32,uv:vec2f,world:vec3f,normal:vec3f)->vec2f {
    if space==1.0 {return world.xz;}
    if space==2.0 {return vec2f(select(world.x,world.z,abs(normal.x)>0.5),world.y);}
    return uv;
}
fn material_color(index:u32,uv:vec2f,world:vec3f,normal:vec3f)->vec4f {
    let unlit=local_materials[index].base.a;
    var color=local_materials[index].base;
    let count=min(local_materials[index].info.z,4u);
    for(var i=0u;i<count;i+=1u) {
        let layer=local_materials[index].layers[i];
        let raw=material_coordinates(layer.coord.x,uv,world,normal);
        var q=raw*layer.coord.yz;
        switch u32(layer.alternate.w) {
            case 1u: {
                let cell=vec2i(floor(q));
                if ((cell.x ^ cell.y) & 1)!=0 {color=vec4f(color.rgb*layer.params.x,color.a);}
            }
            case 2u: {
                var value=q[u32(layer.params.x)];
                if layer.params.w>0.0 {value=abs(value);}
                if abs(value-layer.params.y)<layer.params.z {color=layer.color;}
            }
            case 3u: {
                let flags=u32(layer.coord.w);
                if (flags & 1u)!=0u {q.x=fract(q.x);}
                if (flags & 2u)!=0u {q.y=fract(q.y);}
                let gap=layer.params.y;
                if all(raw>layer.clip.xy) && all(raw<layer.clip.zw)
                    && all(q>layer.bounds.xy) && all(q<layer.bounds.zw)
                    && abs(normal.y)<layer.params.x
                    && (gap==0.0 || abs(q.x-0.5*(layer.bounds.x+layer.bounds.z))>gap) {
                    let height=layer.bounds.w-layer.bounds.y;
                    let t=select(clamp((q.y-layer.bounds.y)/height,0.0,1.0),q.y,(flags & 2u)!=0u);
                    color=vec4f(mix(layer.color.rgb,layer.alternate.rgb,t),layer.color.a);
                }
            }
            case 4u: {
                color=vec4f(select(layer.alternate.rgb,layer.color.rgb,world[u32(layer.params.x)]>layer.params.y),layer.color.a);
            }
            case 5u: {
                q=fract(q);
                let edge=min(min(uv.x,1.0-uv.x),min(uv.y,1.0-uv.y));
                if (color.a==0.0 || layer.params.w>0.0) && (q.y<layer.params.x || edge<layer.params.y) {
                    color=vec4f(color.rgb*layer.params.z,color.a);
                }
            }
            case 6u: {
                let value=vec2f(select(raw.x,abs(raw.x),layer.params.z>0.0),select(raw.y,abs(raw.y),layer.params.w>0.0));
                q=fract(value*layer.coord.yz);
                if any(q<layer.params.xy) {color=layer.color;}
            }
            default: {}
        }
        color.a=max(color.a,unlit);
    }
    return color;
}
