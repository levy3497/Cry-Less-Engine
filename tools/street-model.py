"""Original geometric bear for the MIT-licensed street example."""
import json
import math
import hashlib
import struct
from pathlib import Path

root = Path(__file__).resolve().parents[1] / "examples/projects/street"
data = bytearray()
views, accessors, points, normals, joints, indices = [], [], [], [], [], []


def put(kind, rows, fmt="f"):
    raw = b"".join(struct.pack("<" + fmt * len(row), *row) for row in rows)
    views.append(dict(buffer=0, byteOffset=len(data), byteLength=len(raw)))
    data.extend(raw)
    data.extend(bytes(-len(data) % 4))
    accessors.append(dict(bufferView=len(views)-1, count=len(rows), type=kind,
                          componentType={"f":5126, "B":5121, "H":5123}[fmt]))
    return len(views)-1


colors = []

def oval(center, radii, joint, tint=(.68,.52,.4)):
    base = len(points)
    for i in range(7):
        lat = math.pi * (i / 6 - .5)
        for j in range(12):
            lon = math.pi * j / 6
            v = math.cos(lat)*math.cos(lon), math.sin(lat), math.cos(lat)*math.sin(lon)
            points.append([c+r*x for c,r,x in zip(center,radii,v)])
            n = [x/r for x,r in zip(v,radii)]
            normals.append([x/math.hypot(*n) for x in n])
            joints.append([joint,0,0,0])
            colors.append([*tint,1])
            if i:
                a = base + 12*(i-1) + j
                b = base + 12*(i-1) + (j+1)%12
                if i > 1:
                    indices.extend([a,a+12,b])
                if i < 6:
                    indices.extend([b,a+12,b+12])


oval((0,.65,0),(.36,.47,.28),0)
oval((0,1.26,0),(.43,.37,.33),1)
oval((0,1.18,.28),(.21,.14,.14),1,(1,1,1))
oval((0,1.23,.414),(.073,.046,.036),1,(.05,.08,.14))
oval((0,.66,.227),(.228,.29,.075),0,(1,1,1))
for side in [-1,1]:
    oval((side*.31,1.55,0),(.15,.15,.1),1)
    oval((side*.39,.77,0),(.12,.3,.13),0)
    oval((side*.19,.19,0),(.16,.19,.24),0)
    oval((side*.17,1.33,.303),(.046,.057,.048),1,(.033,.06,.12))
    oval((side*.17-.01,1.35,.353),(.014,.016,.01),1,(1,1,1))
attrs = dict(COLOR_0=put("VEC4",colors),POSITION=put("VEC3",points), NORMAL=put("VEC3",normals),
             JOINTS_0=put("VEC4",joints,"B"), WEIGHTS_0=put("VEC4",[[1,0,0,0]]*len(points)))
accessors[attrs["POSITION"]].update(min=list(map(min,zip(*points))),max=list(map(max,zip(*points))))
idx = put("SCALAR",[[i] for i in indices],"H")
bind = put("MAT4",[[1,0,0,0,0,1,0,0,0,0,1,0,0,y,0,1] for y in [0,-1]])
time = put("SCALAR",[[0],[.5]])
accessors[time].update(min=[0],max=[.5])
rot = put("VEC4",[[0,0,math.sin(a),math.cos(a)] for a in [-.16,.16]])
doc = dict(asset=dict(version="2.0"),scene=0,scenes=[dict(nodes=[0,1])],
           nodes=[dict(mesh=0,skin=0),dict(children=[2]),dict(translation=[0,1,0])],
           meshes=[dict(primitives=[dict(attributes=attrs,indices=idx,material=0)])],
           materials=[dict(pbrMetallicRoughness=dict(baseColorFactor=[.64,.25,.07,1]))],
           skins=[dict(joints=[1,2],inverseBindMatrices=bind)],
           animations=[dict(samplers=[dict(input=time,output=rot)],
                            channels=[dict(sampler=0,target=dict(node=2,path="rotation"))])],
           buffers=[dict(byteLength=len(data))],bufferViews=views,accessors=accessors)
header = json.dumps(doc).encode()
header += b" " * (-len(header)%4)
glb = (struct.pack("<4sIII4s",b"glTF",2,28+len(header)+len(data),len(header),b"JSON")
       +header+struct.pack("<I4s",len(data),b"BIN\0")+data)
(root/"assets").mkdir(exist_ok=True)
(root/"assets/bear.glb").write_bytes(glb)
scene = root/"scene-avenue.json"
snapshot = json.loads(scene.read_text())
snapshot["model"] = dict(id="avenue",version=1,sha256=hashlib.sha256(glb).hexdigest())
scene.write_text(json.dumps(snapshot,indent=2)+"\n")
