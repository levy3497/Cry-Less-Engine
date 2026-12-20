import assert from 'node:assert/strict';
import {spawn, execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {once} from 'node:events';
import {createInterface} from 'node:readline';
import {mkdtemp, rm, readFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
const [binary, backend='vulkan'] = process.argv.slice(2);
assert.ok(binary);
const sha256=bytes=>createHash('sha256').update(bytes).digest('hex');
const provenance={
 binary_sha256:sha256(await readFile(resolve(binary))),
 lock_sha256:sha256(await readFile('Cargo.lock')),
 revision:execFileSync('git',['rev-parse','HEAD'],{encoding:'utf8'}).trim(),
 working_tree_dirty:execFileSync('git',['status','--porcelain'],{encoding:'utf8'}).trim().length>0,
 capture_mode_requested:process.env.CRYLESS_CAPTURE_MODE ?? null
};
const dir=await mkdtemp(join(tmpdir(),'cryless-profile-'));
const results=[];
try {
for (const enabled of [false,true,false,true]) {
 const env={...process.env}; delete env.CRYLESS_STAGE_PROFILE;
 if(enabled) env.CRYLESS_STAGE_PROFILE='1';
 const child=spawn(resolve(binary),['session','--project',resolve('examples/projects/minimal'),'--captures',dir,'--backend',backend],{env,stdio:['pipe','pipe','pipe']});
 const samples=[];
 const records=[];
 const runs=[];
 const errLines=createInterface({input:child.stderr});
 errLines.on('line',line=>{try {const x=JSON.parse(line); if(x.kind==='cpu_stages') samples.push(x);} catch {}});
 const lines=createInterface({input:child.stdout})[Symbol.asyncIterator]();
 let id=0;
 async function call(op,args={}) {
  const request_id=String(++id);
  const timer=setTimeout(()=>child.kill(),65000);
  try {
   child.stdin.write(JSON.stringify({schema:1,request_id,op,...args})+'\n');
   const {value}=await lines.next(); assert.ok(value);
   const r=JSON.parse(value); assert.equal(r.request_id,request_id); assert.equal(r.ok,true,value); return r.data;
  } finally {clearTimeout(timer);}
 }
 const exit=once(child,'close');
 try {
  const {project_id}=await call('project.open');
  const state=JSON.parse(await readFile('examples/scenes/pyramids.json','utf8')).state;
  await call('scene.create',{project_id,state});
  const run=await call('run.start',{project_id,scene_id:state.id});
  assert.equal(run.backend.toLowerCase(),backend.toLowerCase());
  const args={run_id:run.run_id};
  await delay(300);
  const a=await call('run.state',{...args,summary:true});
  const start=performance.now(); await delay(1500);
  const b=await call('run.state',{...args,summary:true});
  const elapsed=performance.now()-start;
  const capture=await call('run.capture',args);
  await delay(100);
  const stop=await call('run.stop',args);
  runs.push({backend:run.backend,capture_frame:capture.frame,stop_frame:stop.frame});
  const again=await call('run.start',{project_id,scene_id:state.id});
  await delay(150);
  const capture2=await call('run.capture',{run_id:again.run_id});
  await delay(100);
  const stop2=await call('run.stop',{run_id:again.run_id});
  assert.equal(again.backend.toLowerCase(),backend.toLowerCase());
  runs.push({backend:again.backend,capture_frame:capture2.frame,stop_frame:stop2.frame});
  results.push({enabled,backend,frames:b.frame-a.frame,elapsed_ms:elapsed});
 } finally {
  child.stdin.end(); const timer=setTimeout(()=>child.kill(),5000);
  try {const [code,signal]=await exit; assert.equal(code,0,'engine exit '+signal);} finally {clearTimeout(timer);}
 }
 if(enabled) {
  assert.equal(new Set(samples.map(s=>s.run)).size,2,'missing run');
  let index=0;
  for (const run of new Set(samples.map(s=>s.run))) {
   const group=samples.filter(s=>s.run===run);
   assert.equal(group[0].frame,1,'missing first frame');
   for(let i=1;i<group.length;i++) assert.equal(group[i].frame,group[i-1].frame+1,'frame gap');
   const expected=runs[index++];
   assert.equal(group.at(-1).frame,expected.stop_frame,'missing final frame');
   assert.ok(group.some(s=>s.frame===expected.capture_frame && ['direct','second'].includes(s.capture_mode)),'missing capture frame');
   for(const sample of group) {
    assert.equal(typeof sample.timestamp_supported,'boolean');
    assert.equal(sample.gpu_timestamps,null);
    assert.equal(sample.dropped_before,0,'queue loss');
    assert.ok([1,2].includes(sample.passes));
    const names=sample.stages_ns.map(([name])=>name);
    const expectedNames=['acquire','prepare','submit','present'];
    assert.equal(typeof sample.surface_copy_src,'boolean');
    if(sample.capture_mode!==null) {
     assert.ok(['direct','second'].includes(sample.capture_mode));
     assert.equal(sample.passes,sample.capture_mode==='direct'?1:2);
     if(sample.capture_mode==='direct') assert.equal(sample.surface_copy_src,true);
     expectedNames.push('readback_wait','convert','publish');
    } else assert.equal(sample.passes,1);
    assert.deepEqual(names,expectedNames);
    assert.ok(sample.stages_ns.every(([,ns])=>Number.isSafeInteger(ns)&&ns>=0));
   }
   records.push({run,first_frame:group[0].frame,last_frame:group.at(-1).frame,...expected});
  }
  assert.ok(samples.some(s=>s.passes===1),'missing ordinary pass');
  assert.ok(samples.some(s=>s.capture_mode!==null),'missing capture');
  results.at(-1).runs=records;
  results.at(-1).samples=samples.length;
  results.at(-1).capture_samples=samples.filter(s=>s.capture_mode!==null);
  results.at(-1).capture_modes_effective=[...new Set(results.at(-1).capture_samples.map(s=>s.capture_mode))];
  results.at(-1).surface_copy_src=[...new Set(results.at(-1).capture_samples.map(s=>s.surface_copy_src))];
  assert.equal(results.at(-1).capture_modes_effective.length,1,'capture mode changed during collection');
  assert.equal(results.at(-1).surface_copy_src.length,1,'surface usage changed during collection');
  const requested=provenance.capture_mode_requested;
  const effective=results.at(-1).capture_modes_effective[0];
  const configured=results.at(-1).surface_copy_src[0];
  if(requested==='direct') assert.equal(effective,configured?'direct':'second');
  else assert.equal(effective,'second');
  if(requested!=='direct' && requested!=='surface-second') assert.equal(configured,false);
  results.at(-1).fallback=(requested==='direct'||requested==='surface-second') && !configured;
  results.at(-1).dropped=samples.reduce((n,s)=>n+s.dropped_before,0);
 } else assert.equal(samples.length,0);
}
console.log(JSON.stringify({provenance,results},null,2));
} finally {await rm(dir,{recursive:true,force:true});}
