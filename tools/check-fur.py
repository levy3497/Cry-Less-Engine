import tempfile,json,subprocess,shutil
from pathlib import Path
with tempfile.TemporaryDirectory() as t:
 root=Path(t)
 shutil.copytree("examples/projects/street",root/'project')
 f=root/'project/scene-avenue.json'
 j=json.loads(f.read_text())
 def pair(shadows,backend):
  j['state']['sun']['shadows']=shadows
  f.write_text(json.dumps(j))
  p=subprocess.Popen(['target/debug/cryless.exe','session','--project',str(root/'project'),'--captures',str(root/'shots'),'--backend',backend,'--role','evaluator'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True)
  def req(op,**args):
   p.stdin.write(json.dumps(dict(schema=1,op=op,request_id='x',**args))+'\n');p.stdin.flush()
   r=json.loads(p.stdout.readline());assert r['ok'],r;return r['data']
  try:
   req('project.open')
   rid=req('run.start',project_id='street',scene_id='avenue',control='commanded')['run_id']
   def shot():
    path=root/'shots'/req('run.capture',run_id=rid)['path']
    return path.read_bytes().split(b'\n',3)[3]
   a=shot()
   req('game.step',run_id=rid,round_id=1,expected_step=0,steps=30,direction='neutral')
   b=shot()
   req('game.reset',run_id=rid,round_id=1,expected_step=30)
   assert a==shot()
   return a,b
  finally:p.stdin.close();p.wait()
 for dist in [3,7,12]:
  j['state']['camera'].update(position=[0,1.6,3+dist],target=[0,.9,3])
  j['state']['sun']['direction']=[.3,-1,-.6 if dist==3 else .6]
  walker=j['state']['objects'][1]
  walker.pop('material',None)
  base=pair(False,'dx12')
  for material in ['fur_cards','fur_shell']:
   walker['material']=material
   coated=pair(False,'dx12')
   masks=[set(i//3 for i,(a,b) in enumerate(zip(x,y)) if a!=b) for x,y in zip(base,coated)]
   print(dist,material,len(masks[0]),len(masks[1]),len(masks[0]^masks[1]),flush=True)
   assert (len(masks[0]^masks[1])>0)==(dist<10)
