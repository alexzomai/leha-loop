#!/usr/bin/env python3
"""Black-box tests of the lexa-flow binary: real temporary Git worktrees and a fake hc (Core).
Never launches agents or touches user projects. Build first: cargo build && python3 tests/test_cli.py"""
import time
import concurrent.futures
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT=Path(__file__).resolve().parent.parent
BIN=os.environ.get('LEXA_FLOW_BIN',str(ROOT/'target/debug/lf'))
HC=r'''#!/usr/bin/env python3
import fcntl,json,os,sys
from pathlib import Path
root=Path(os.environ['FIXTURE']); args=sys.argv[1:]
with open(root/'hc.lock','a') as lock:
 fcntl.flock(lock,fcntl.LOCK_EX)
 db=json.loads((root/'hc.json').read_text())
 with open(root/'calls.jsonl','a') as f:f.write(json.dumps(args)+'\n')
 if args[0]=='get':
  t=next((v for k,v in db.items() if args[1] in [k,v.get('name')]),None)
  if t is None:sys.exit(3)
  print(json.dumps(t))
 elif args[0]=='ls':
  if os.environ.get('HC_LS_FAIL'):sys.exit(3)
  print(json.dumps({'terminals':list(db.values())}))
 elif args[0]=='run':
  seq=root/'hc.seq';n=int(seq.read_text())+1 if seq.exists() else len(db)+1;seq.write_text(str(n))  # an address is never reused
  address='t'+str(n); labels={}
  for i,a in enumerate(args):
   if a=='--label':k,v=args[i+1].split('=',1);labels[k]=v
  db[address]={'address':address,'name':args[args.index('--name')+1],'parent':args[args.index('--parent')+1] if '--parent' in args else None,
   'cwd':args[args.index('--cwd')+1],'state':os.environ.get('HC_NEW_STATE','live'),'labels':labels,'status':{'state':os.environ.get('HC_NEW_STATUS','working'),'app':'claude-code'},'screen':os.environ.get('HC_NEW_SCREEN','')}
  (root/'hc.json').write_text(json.dumps(db))
  print('{}' if os.environ.get('HC_EMPTY_RUN') else json.dumps({'address':address}))
 elif args[0]=='send':
  if os.environ.get('HC_SEND_FAIL'):sys.exit(3)
  t=next((v for k,v in db.items() if args[1] in [k,v.get('name')]),None)
  if t and 'after_send' in t:  # what the agent does once it gets a message
   after=t.pop('after_send');t['status']['state']=after.get('state',t['status']['state']);t['turn']=after.get('turn',t.get('turn',0))
   if 'screen' in after:t['screen']=after['screen']
   (root/'hc.json').write_text(json.dumps(db))
  print('sent')
 elif args[0]=='label':
  for value in args[2:]:k,v=value.split('=',1);db[args[1]]['labels'][k]=v
  (root/'hc.json').write_text(json.dumps(db));print('{}')
 elif args[0]=='kill':
  t=next((v for k,v in db.items() if args[1] in [k,v.get('name')]),None)
  if t is None:sys.exit(3)
  t['state']='finished';(root/'hc.json').write_text(json.dumps(db))
 elif args[0]=='rm':
  key=next((k for k,v in db.items() if args[1] in [k,v.get('name')]),None)
  if key is None:sys.exit(3)
  del db[key];(root/'hc.json').write_text(json.dumps(db))
 elif args[0]=='connect':
  req=json.loads(sys.stdin.readline());path=root/'layout.json'
  doc=json.loads(path.read_text()) if path.exists() else {'version':1,'value':{'spaces':[{'id':'boss-space','name':'boss','tabs':[]}]}}
  if req['method']=='doc.set':
   doc={'version':doc['version']+1,'value':req['params']['value']};path.write_text(json.dumps(doc))
  print(json.dumps({'jsonrpc':'2.0','id':1,'result':doc}))
 elif args[0]=='read':
  t=next((v for k,v in db.items() if args[1] in [k,v.get('name')]),None)
  print(t.get('screen','') if t else '')
 elif args[0]=='keys':
  t=next((v for k,v in db.items() if args[1] in [k,v.get('name')]),None)
  if t and args[2]=='down':t['screen']=t.get('screen','').replace('❯ No, exit','  No, exit').replace('  Yes, ','❯ Yes, ')
  if t and args[2]=='enter':  # the next dialog, if the fixture has one, otherwise the agent starts working
   more=t.pop('next_screens',None) or os.environ.get('HC_NEXT_SCREEN','').split('|||')[1:] if not t.get('dialogs_done') else []
   t['dialogs_done']=True
   if more:t['screen']=more[0];t['next_screens']=more[1:]
   else:t['screen']='';t['status']['state']='working'
  if t:(root/'hc.json').write_text(json.dumps(db))
  print('')
 elif args[0]=='wait':print('')
 else:sys.exit(4)
'''


class Conf:
    """The fixture project's .lexa-flow/config.env. A change is approved at once unless the test says otherwise."""
    def __init__(self,test):self.test=test;self.path=test.repo/'.lexa-flow/config.env'
    def read_text(self):return self.path.read_text()
    def write_text(self,text,trust=True):
        self.path.parent.mkdir(exist_ok=True);self.path.write_text(text)
        if trust:subprocess.run([BIN,'trust'],cwd=self.test.repo,env=self.test.env,check=True,capture_output=True)

class TaskTests(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory(prefix='lexa-tasks-')
        self.root=Path(self.tmp.name); self.repo=self.root/'repo'; self.repo.mkdir()
        self.home=self.root/'home'; self.home.mkdir()
        (self.root/'bin').mkdir(); (self.root/'bin/hc').write_text(HC); (self.root/'bin/hc').chmod(0o755)
        self.env={k:v for k,v in os.environ.items() if not k.startswith(('FB_','LEXA_','HC_'))}
        self.env.update(HOME=str(self.home),FIXTURE=str(self.root),FB_REPO=str(self.repo),FB_PROJ='fixture',FB_TASK_HOME=str(self.root/'durable'),
            HC_TERMINAL_ID='boss',MAX_PARALLEL_WORKERS='2',LEXA_FLOW_NO_TRUST='1',LEXA_FLOW_TEST_FAST='1',PATH=str(self.root/'bin')+':/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin',
            GIT_CONFIG_GLOBAL=os.devnull,GIT_CONFIG_SYSTEM=os.devnull,GIT_AUTHOR_NAME='Fixture',GIT_AUTHOR_EMAIL='fixture@example.invalid',GIT_COMMITTER_NAME='Fixture',GIT_COMMITTER_EMAIL='fixture@example.invalid')
        self.db({'boss':{'address':'boss','name':'boss','state':'live','status':{'state':'idle','app':'pi'},'labels':{'herdr.space':'boss-space'}}})
        self.git('init','-q','-b','main')
        for name in ['a.txt','b.txt','c.txt']:(self.repo/name).write_text('base\n')
        self.git('add','.');self.git('-c','commit.gpgsign=false','commit','-qm','base')
        # The project's config lives in the repository and is approved, as after the Boss's own edit.
        self.conf=Conf(self);self.conf.write_text('WORKER_CMD=(fixture-worker --model fixture)\nMERGER_RESET=""\nWORKER_PORTS=4100-4120\nPREFIX=fixture-\n')
        self.local=self.repo/'.lexa-flow/local'
        self.brief=self.root/'brief.md';self.brief.write_text('Fixture bounded task; no secrets.')
        self.report=self.root/'report.md';self.report.write_text('Fixture evidence and checks.')
    def tearDown(self):self.tmp.cleanup()
    def db(self,value=None):
        path=self.root/'hc.json'
        if value is not None:path.write_text(json.dumps(value))
        return json.loads(path.read_text())
    def git(self,*args,where=None):
        return subprocess.check_output(['git','-C',str(where or self.repo),*args],env=self.env,text=True,stderr=subprocess.STDOUT).strip()
    def call(self,*args,ok=True,env=None,cmd='task'):
        r=subprocess.run([BIN,cmd,*map(str,args)],cwd=self.repo,env={**self.env,**(env or {})},text=True,capture_output=True,timeout=30)
        if ok:self.assertEqual(r.returncode,0,r.stderr)
        else:self.assertNotEqual(r.returncode,0,r.stdout)
        return r
    def cli(self,*args,**kw):return json.loads(self.call(*args,**kw).stdout)
    def add(self,branch='feature',owned='a.txt',deps=(),owner=None):
        args=['add','--branch',branch,'--name','w-'+branch,'--brief',self.brief,'--owns',owned]
        for d in deps:args.extend(['--depends-on',d])
        if owner:args.extend(['--owner',owner])
        return self.cli(*args)['id']
    def task(self,key):return self.cli('show',key)
    def launch(self,key):self.cli('start',key);return self.task(key)
    def calls(self,kind):
        p=self.root/'calls.jsonl'
        return [x for x in map(json.loads,p.read_text().splitlines()) if x[0]==kind] if p.exists() else []
    def change(self,t,file='a.txt',body='feature\n'):
        (Path(t['worktree'])/file).write_text(body);self.git('add',file,where=t['worktree']);self.git('-c','commit.gpgsign=false','commit','-qm','change',where=t['worktree'])
        return self.git('rev-parse','HEAD',where=t['worktree'])
    def report_as(self,t,state,**kw):return self.cli('report',t['id'],'--state',state,'--file',self.report,env={'HC_TERMINAL_ID':t['terminal'],**kw})
    def approve(self,t):
        self.report_as(t,'ready_for_review')
        head=self.git('rev-parse','HEAD',where=t['worktree'])
        review=self.local/'reviews'/('review-'+t['branch']+'.md')
        review.write_text(t['branch']+'@'+head+': APPROVED — fixture\n')
        self.report_as(t,'approved');return head
    def layout(self):return json.loads((self.root/'layout.json').read_text())['value']
    def panes(self,x):
        if isinstance(x,dict):return ([x['content']['terminal']] if 'terminal' in (x.get('content') or {}) else [])+[t for y in x.values() for t in self.panes(y)]
        return [t for y in x for t in self.panes(y)] if isinstance(x,list) else []
    def finish_terminal(self,t):
        db=self.db();db[t['terminal']]['state']='finished';self.db(db)

    def test_brief_is_durable_and_no_agent_starts_on_add(self):
        key=self.add();t=self.task(key);self.brief.unlink()
        self.assertIn('Fixture',Path(t['brief']).read_text());self.assertEqual(t['state'],'todo');self.assertFalse(self.calls('run'))
    def test_native_launch_and_metadata(self):
        t=self.launch(self.add());call=self.calls('run')[0]
        self.assertEqual(call[call.index('--parent')+1],'boss');self.assertIn('--keep',call);self.assertIn('--outlive-parent',call)
        self.assertIn('lexa.task='+t['id'],call);self.assertIn('lexa.project=fixture',call);self.assertEqual(t['state'],'working')
        self.assertIn('FB_PROJ=fixture',call);self.assertIn('FB_REPO='+str(self.repo),call);self.assertIn('FB_TASK_HOME='+str(self.root/'durable'),call)
        runtime=json.loads((self.local/'state.json').read_text())
        self.assertEqual(runtime['feature']['task_id'],t['id']);self.assertEqual(call[call.index('--cwd')+1],t['worktree']);self.assertEqual(runtime['feature']['parent'],'boss')
        space=self.layout()['spaces'][-1];self.assertEqual(space['folder'],t['worktree'])
        self.assertTrue(any('herdr.space='+space['id'] in c for c in self.calls('label')))
    def test_direct_launcher_registers_conservative_ownership(self):
        self.call('direct','direct-worker',self.brief,cmd='mkworker')
        ts=self.cli('list');self.assertEqual(len(ts),1);self.assertEqual(ts[0]['owns'],['.']);self.assertEqual(ts[0]['state'],'working')
    def test_capacity_queues_without_starting_extra_worker(self):
        self.env['MAX_PARALLEL_WORKERS']='1';a=self.add('one');b=self.add('two','b.txt')
        self.launch(a);self.cli('start',b);self.assertEqual(self.task(b)['state'],'queued');self.assertEqual(len(self.calls('run')),1)
    def test_overlapping_scopes_are_serialized(self):
        a=self.add('one','src');b=self.add('two','src/api');self.launch(a);self.cli('start',b)
        self.assertEqual(self.task(b)['state'],'queued');self.assertEqual(len(self.calls('run')),1)
    def test_disjoint_scopes_run_concurrently(self):
        self.launch(self.add('one'));self.launch(self.add('two','b.txt'));self.assertEqual(len(self.calls('run')),2)
    def test_dependencies_wait_for_reviewed_actual_merge_and_acceptance(self):
        a=self.add('one');b=self.add('two','b.txt',[a]);self.cli('start',b);t=self.launch(a);self.change(t)
        self.approve(t);self.assertEqual(len(self.calls('run')),1)
        self.call('accept',a,ok=False);self.assertEqual(self.task(a)['state'],'approved')
        self.git('-c','commit.gpgsign=false','merge','--no-ff','-m','fixture merge','one')
        self.cli('accept',a);self.assertEqual(self.task(a)['state'],'merged');self.assertEqual(self.task(b)['state'],'working')
        self.assertEqual(self.git('rev-parse','HEAD',where=self.task(b)['worktree']),self.git('rev-parse','main'))
    def test_no_review_means_no_acceptance(self):
        t=self.launch(self.add());self.change(t);self.call('accept',t['id'],ok=False)
    def test_ready_report_rejects_out_of_scope_changes(self):
        t=self.launch(self.add());self.change(t,'b.txt')
        self.call('report',t['id'],'--state','ready_for_review','--file',self.report,env={'HC_TERMINAL_ID':t['terminal']},ok=False)
        self.assertEqual(self.task(t['id'])['state'],'working');self.assertFalse(self.calls('send'))
    def test_ready_report_rejects_dirty_checkout(self):
        t=self.launch(self.add());(Path(t['worktree'])/'a.txt').write_text('dirty')
        self.call('report',t['id'],'--state','ready_for_review','--file',self.report,env={'HC_TERMINAL_ID':t['terminal']},ok=False)
    def test_report_is_saved_and_delivered_once_without_force(self):
        t=self.launch(self.add());r=self.report_as(t,'question');self.report_as(t,'question')
        self.assertTrue(Path(r['report']).exists());self.assertEqual(r['delivery'],'delivered');self.assertEqual(len(self.calls('send')),1)
        self.assertNotIn('--force',self.calls('send')[0]);self.assertEqual(self.task(t['id'])['state'],'question')
    def test_reporter_must_be_actual_worker(self):
        t=self.launch(self.add());self.call('report',t['id'],'--state','question','--file',self.report,ok=False);self.assertFalse(self.calls('send'))
    def test_delivery_failure_is_retained_without_blind_duplicate(self):
        t=self.launch(self.add());r=self.report_as(t,'question',HC_SEND_FAIL='1');self.assertIn('uncertain',r['delivery'])
        self.report_as(t,'question');self.cli('deliver');self.assertEqual(len(self.calls('send')),1)
        self.cli('deliver','--retry-uncertain');self.assertEqual(len(self.calls('send')),2)
    def test_no_automatic_send_to_owners_shell(self):
        t=self.launch(self.add());db=self.db();db['boss'].update(status=None,argv=['/bin/bash']);self.db(db)
        r=self.report_as(t,'question');self.assertEqual(r['delivery'],'pending');self.assertFalse(self.calls('send'))
    def test_stale_agent_status_on_restored_shell_cannot_receive_report(self):
        t=self.launch(self.add());db=self.db();db['boss'].update(pid=123,foreground={'pid':123,'argv':['/bin/bash']},argv=['/bin/bash'])
        self.db(db);r=self.report_as(t,'question');self.assertEqual(r['delivery'],'pending');self.assertFalse(self.calls('send'))
    def test_recovery_leaves_live_agent_alone(self):
        t=self.launch(self.add());self.cli('recover','--apply');self.call('resume',t['id'],ok=False);self.assertEqual(len(self.calls('run')),1)
    def test_recovery_disconnect_does_not_mark_lost(self):
        t=self.launch(self.add());self.call('recover','--apply',env={'HC_LS_FAIL':'1'},ok=False);self.assertEqual(self.task(t['id'])['state'],'working')
    def test_resume_retains_existing_checkout_commits_and_dirty_files(self):
        t=self.launch(self.add());head=self.change(t);(Path(t['worktree'])/'a.txt').write_text('unfinished\n');self.finish_terminal(t)
        self.cli('recover');self.assertEqual(self.task(t['id'])['state'],'working')
        self.cli('recover','--apply');self.assertEqual(self.task(t['id'])['state'],'lost');self.cli('resume',t['id'])
        n=self.task(t['id']);self.assertEqual(n['worktree'],t['worktree']);self.assertEqual(self.git('rev-parse','HEAD',where=n['worktree']),head)
        self.assertEqual((Path(n['worktree'])/'a.txt').read_text(),'unfinished\n');self.assertEqual(len(self.calls('run')),2)
    def test_ambiguous_launch_preserves_checkout_and_recovery_reattaches(self):
        key=self.add();self.call('start',key,env={'HC_EMPTY_RUN':'1'},ok=False);t=self.task(key)
        self.assertEqual(t['state'],'lost');self.assertTrue(Path(t['worktree']).is_dir());self.assertEqual(len(self.calls('run')),1)
        self.cli('recover','--apply');self.assertEqual(self.task(key)['state'],'working');self.call('resume',key,ok=False);self.assertEqual(len(self.calls('run')),1)
    def test_setup_failure_rolls_back_new_checkout_but_keeps_task(self):
        key=self.add();self.call('start',key,env={'WT_SETUP':'false'},ok=False)
        self.assertEqual(self.task(key)['state'],'failed');self.assertFalse(self.calls('run'));self.assertFalse((self.home/'.herdr/worktrees/fixture/feature').exists())
    def test_failed_git_creation_does_not_delete_a_branch_created_by_someone_else(self):
        key=self.add();real_git=shutil.which('git')
        shim=self.root/'bin/git'
        shim.write_text('#!/usr/bin/env python3\nimport subprocess,sys\na=sys.argv[1:]\nif "worktree" in a and "add" in a:\n subprocess.check_call('+repr([real_git,'-C',str(self.repo),'branch','feature'])+')\n sys.exit(1)\nsys.exit(subprocess.call(['+repr(real_git)+',*a]))\n');shim.chmod(0o755)
        self.call('start',key,ok=False)
        self.assertEqual(self.git('rev-parse','feature'),self.git('rev-parse','main'));self.assertFalse(self.calls('run'))
    def test_corrupt_registry_is_not_reset(self):
        key=self.add();p=self.root/'durable/tasks.json';p.write_text('{broken')
        self.call('list',ok=False);self.assertEqual(p.read_text(),'{broken')
    def test_concurrent_adds_preserve_every_task(self):
        with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
            keys=list(pool.map(lambda n:self.add('feature'+str(n),'a.txt'),range(8)))
        self.assertEqual(len(set(keys)),8);self.assertEqual(len(self.cli('list')),8)
    def test_concurrent_starts_respect_capacity(self):
        self.env['MAX_PARALLEL_WORKERS']='1';a=self.add('one');b=self.add('two','b.txt')
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:list(pool.map(lambda key:self.cli('start',key),[a,b]))
        self.assertEqual(len(self.calls('run')),1)
    def test_other_coordinators_queue_does_not_block_dispatch(self):
        db=self.db();db['other']={**db['boss'],'address':'other','name':'other'};self.db(db)
        a=self.add('one');b=self.add('two','b.txt',[a],owner='other');self.cli('start',b,env={'HC_TERMINAL_ID':'other'})
        self.launch(a);self.assertEqual(self.task(a)['state'],'working');self.assertEqual(self.task(b)['state'],'queued')
    def test_legacy_worker_can_be_adopted_without_restarting_it(self):
        wt=self.root/'legacy';self.git('worktree','add','-qb','legacy',str(wt),'main')
        db=self.db();db['legacy-worker']={'address':'legacy-worker','name':'legacy-worker','parent':'boss','state':'live','status':{'state':'idle','app':'claude-code'},'labels':{}};self.db(db)
        self.cli('list');runtime=self.local/'state.json'
        runtime.write_text(json.dumps({'legacy':{'worker':'legacy-worker','term':'legacy-worker','parent':'boss','wt':str(wt),'port':'4110','phase':'working','task':str(self.brief)}}))
        key=self.add();self.cli('start',key);self.assertFalse(self.calls('run'))
        adopted=self.cli('adopt','legacy','--owns','b.txt');self.assertEqual(adopted['terminal'],'legacy-worker');self.assertFalse(self.calls('run'))
        self.cli('schedule');self.assertEqual(len(self.calls('run')),1)
    def orphan(self,branch='orphan',file='a.txt'):
        """A branch with commits and its own worktree, and no worker: work begun before the tool was installed."""
        wt=self.root/('wt-'+branch);self.git('worktree','add','-qb',branch,str(wt),'main')
        self.change({'worktree':str(wt)},file,'old work\n');return wt
    def test_orphaned_branch_is_adopted_as_lost_and_resumed_in_its_worktree(self):
        wt=self.orphan();head=self.git('rev-parse','HEAD',where=wt);(wt/'a.txt').write_text('unfinished\n')
        r=self.call('adopt','orphan','--worktree',wt,'--owns','a.txt','--brief',self.brief);t=json.loads(r.stdout)
        self.assertEqual((t['state'],t['branch'],t['owner'],t['owns'],t['worktree']),('lost','orphan','boss',['a.txt'],str(wt)))
        self.assertIn(int(t['port']),range(4100,4121));self.assertIn('adopted_orphan',[e['kind'] for e in t['history']])
        self.assertIn('lf task resume '+t['id'],r.stderr);self.assertFalse(self.calls('run'))
        # Unmerged work keeps its files: another task on them waits, and recovery leaves the record alone.
        other=self.add('other','a.txt');self.cli('start',other);self.assertEqual(self.task(other)['state'],'queued');self.assertFalse(self.calls('run'))
        self.cli('recover','--apply');self.assertEqual(self.task(t['id'])['state'],'lost')
        self.cli('resume',t['id'],env={'WT_SETUP':'touch setup-ran'});run=self.calls('run')
        self.assertEqual(len(run),1);self.assertEqual(run[0][run[0].index('--cwd')+1],str(wt));self.assertIn('Fixture bounded task',run[0][-1])
        self.assertFalse((wt/'setup-ran').exists());self.assertEqual(self.git('rev-parse','HEAD',where=wt),head);self.assertEqual((wt/'a.txt').read_text(),'unfinished\n')
        n=self.task(t['id']);self.assertEqual((n['state'],n['worktree'],n['port'],n['worker']),('working',str(wt),t['port'],'w-orphan'))
        self.assertEqual(run[0][run[0].index('--name')+1],'w-orphan');self.assertIn('its terminal will be w-orphan',r.stderr);self.assertIn('lf task scope '+t['id'],r.stderr)
        # From here it is an ordinary task: report, review, verdict.
        # The worker asks for its review from its own folder, which is not under WT_ROOT, without naming the branch.
        self.git('commit','-qam','finish',where=wt);self.report_as(n,'ready_for_review')
        db=self.db();db[n['terminal']]['status']['state']='idle';db[n['terminal']]['labels'].update({'herdr.space':'worker-space','herdr.tab':'worker-tab'});self.db(db)
        self.call('orphan',cmd='review-ok')
        def here(cmd,where):return subprocess.run([BIN,cmd],cwd=where,env={**self.env,'HC_TERMINAL_ID':n['terminal']},text=True,capture_output=True,timeout=30)
        r=here('review',wt);self.assertEqual(r.returncode,0,r.stderr);self.assertEqual(self.calls('run')[-1][self.calls('run')[-1].index('--name')+1],'fixture-review-orphan')
        r=here('review',self.repo);self.assertEqual(r.returncode,1);self.assertIn('usage: lf review [branch]',r.stderr)
        # A second launch of the same task does get a new terminal name.
        self.finish_terminal(n);self.cli('recover','--apply');self.cli('resume',t['id']);self.assertEqual(self.task(t['id'])['worker'],'w-orphan-r2')
    def test_adopting_an_orphan_refuses_what_it_cannot_verify(self):
        wt=self.orphan();base=['adopt','orphan','--worktree',wt,'--owns','a.txt','--brief',self.brief]
        def refused(args,*words,env=None):
            r=self.call(*args,ok=False,env=env);self.assertEqual(r.returncode,1)
            for w in words:self.assertIn(w,r.stderr)
        refused(['adopt','orphan','--owns','a.txt'],'no legacy worker record','--worktree')
        refused(['adopt','orphan','--worktree',wt,'--owns','a.txt'],'--brief is required')
        refused(['adopt','orphan','--worktree',wt,'--brief',self.brief],'--owns is required')
        refused(['adopt','nobranch','--worktree',wt,'--owns','a.txt','--brief',self.brief],'no branch nobranch')
        refused(['adopt','orphan','--worktree',self.root/'nowhere','--owns','a.txt','--brief',self.brief],'no such directory')
        # Another branch in the worktree, the main checkout, a folder outside the repository, another repository.
        self.git('branch','side','main');refused(['adopt','side','--worktree',wt,'--owns','a.txt','--brief',self.brief],'holds the branch orphan, not side')
        refused(['adopt','main','--worktree',self.repo,'--owns','a.txt','--brief',self.brief],'is the main checkout')
        plain=self.root/'plain';plain.mkdir();refused(['adopt','orphan','--worktree',plain,'--owns','a.txt','--brief',self.brief],'is not a worktree of this repository')
        alien=self.root/'alien';alien.mkdir();self.git('init','-q','-b','orphan',where=alien);self.git('-c','commit.gpgsign=false','commit','-q','--allow-empty','-m','x',where=alien)
        refused(['adopt','orphan','--worktree',alien,'--owns','a.txt','--brief',self.brief],'is not a worktree of this repository')
        # What the branch already changed must be owned.
        refused(['adopt','orphan','--worktree',wt,'--owns','b.txt','--brief',self.brief],'outside --owns','a.txt')
        refused(base+['--port','0'],'--port must be a port number')
        # Never over a running agent: one that works in the checkout, one labelled with the branch, one recorded for it.
        agent={'address':'t9','name':'someone','state':'live','status':{'state':'working','app':'claude-code'},'labels':{}};clean=self.db()
        self.db({**clean,'t9':{**agent,'cwd':str(wt)}});refused(base,'not an orphan','someone')
        self.db({**clean,'t9':{**agent,'labels':{'lexa.branch':'orphan','lexa.project':'fixture'}}});refused(base,'not an orphan')
        self.db({**clean,'t9':agent});self.cli('list');(self.local/'state.json').write_text(json.dumps({'orphan':{'worker':'someone','term':'t9','parent':'boss','wt':str(wt),'port':'4110','phase':'working'}}))
        refused(base,'not an orphan','lf task adopt orphan --owns');self.db(clean);(self.local/'state.json').unlink()
        # The Boss itself may have been opened in that folder; a kept shell in the checkout is not an agent.
        self.db({**clean,'boss':{**clean['boss'],'cwd':str(wt)}});refused(base+['--port','0'],'--port must be a port number')
        self.db({**clean,'t9':{**agent,'cwd':str(wt),'status':None,'argv':['/bin/bash']}});self.assertEqual(self.cli('list'),[])
        # Ownership and ports of unfinished tasks are respected.
        held=self.launch(self.add('holder','a.txt'));refused(base,'owned by unfinished tasks',held['id'])
        both=self.orphan('second','c.txt');second=['adopt','second','--worktree',both,'--owns','c.txt','--brief',self.brief]
        refused(second+['--port',held['port']],'is held by another worker')
        refused(second+['--name','w-holder'],'already uses that branch or terminal name')
        self.assertEqual([x['branch'] for x in self.cli('list')],['holder']);self.assertEqual(len(self.calls('run')),1)
        t=self.cli(*second,'--port','4119','--name','second-worker');self.assertEqual((t['state'],t['port'],t['worker']),('lost','4119','second-worker'))
        refused(second,'already uses that branch')
    def test_orphan_with_a_stale_runtime_record_does_not_hold_other_launches_back(self):
        wt=self.orphan();self.cli('list')
        (self.local/'state.json').write_text(json.dumps({'orphan':{'worker':'gone','term':'t77','parent':'boss','wt':str(wt),'port':'4110','phase':'working'}}))
        other=self.add('other','b.txt');self.cli('start',other);self.assertFalse(self.calls('run'))
        t=self.cli('adopt','orphan','--worktree',wt,'--owns','a.txt','--brief',self.brief);self.assertEqual(t['state'],'lost')
        self.cli('schedule');self.assertEqual(len(self.calls('run')),1);self.assertEqual(self.task(other)['state'],'working')
        self.cli('resume',t['id']);self.assertEqual(self.task(t['id'])['state'],'working')
    def test_a_slice_of_a_feature_can_be_adopted_as_an_orphan(self):
        self.call('add','big',cmd='feature');wt=self.root/'wt-part';self.git('worktree','add','-qb','big-part',str(wt),'big')
        self.change({'worktree':str(wt)},'a.txt','slice\n')
        t=self.cli('adopt','big-part','--worktree',wt,'--owns','a.txt','--brief',self.brief,'--into','big')
        self.assertEqual((t['state'],t['base'],t['into']),('lost','big','big'))
    def test_cache_loss_does_not_lose_registry(self):
        t=self.launch(self.add());shutil.rmtree(self.local);self.assertEqual(self.task(t['id'])['terminal'],t['terminal'])
    def test_cache_loss_does_not_reuse_another_tasks_reserved_port(self):
        a=self.launch(self.add('one'));shutil.rmtree(self.local)
        b=self.launch(self.add('two','b.txt'));self.assertNotEqual(a['port'],b['port'])
    def test_failed_live_worker_keeps_ownership_until_explicit_resolution(self):
        t=self.launch(self.add());self.report_as(t,'failed');self.call('cancel',t['id'],ok=False)
        b=self.add('second');self.cli('start',b);self.assertEqual(self.task(b)['state'],'queued')
    def test_stale_approved_sha_cannot_be_merged_or_accepted(self):
        t=self.launch(self.add());self.change(t);self.approve(t);self.change(t,body='later\n')
        self.call('feature',cmd='merge',ok=False);self.call('accept',t['id'],ok=False)
    def test_invalid_scope_and_dependency_are_rejected(self):
        for scope in ['../outside','/tmp/outside','src/*']:
            self.call('add','--branch','feature','--name','worker','--brief',self.brief,'--owns',scope,ok=False)
        self.call('add','--branch','feature','--name','worker','--brief',self.brief,'--owns','a.txt','--depends-on','T9999',ok=False)
    def test_cancel_queued_task_never_kills_any_terminal(self):
        key=self.add();self.cli('cancel',key);self.assertEqual(self.task(key)['state'],'cancelled');self.assertFalse(self.calls('run'));self.assertFalse(self.calls('kill'))
    def test_scope_change_is_coordinator_only_and_respects_active_ownership(self):
        a=self.launch(self.add('one'));b=self.launch(self.add('two','b.txt'))
        self.call('scope',a['id'],'--owns','b.txt',ok=False)
        self.call('scope',a['id'],'--owns','c.txt',env={'HC_TERMINAL_ID':a['terminal']},ok=False)
        self.cli('scope',a['id'],'--owns','c.txt');self.assertEqual(self.task(a['id'])['owns'],['c.txt'])
    def test_revoked_review_cannot_be_accepted_after_merge(self):
        t=self.launch(self.add());head=self.change(t);self.approve(t)
        self.git('-c','commit.gpgsign=false','merge','--no-ff','-m','fixture merge','feature')
        (self.local/'reviews/review-feature.md').write_text('feature@'+head+': CHANGES REQUESTED — revoked\n')
        self.call('accept',t['id'],ok=False);self.assertEqual(self.task(t['id'])['state'],'approved')
    def test_kept_shell_can_resume_but_unknown_live_program_cannot(self):
        t=self.launch(self.add());db=self.db();db[t['terminal']].update(status=None,argv=['/bin/bash']);self.db(db)
        self.cli('recover','--apply');self.assertEqual(self.task(t['id'])['state'],'lost');self.cli('resume',t['id']);self.assertEqual(len(self.calls('run')),2)
    def test_unknown_live_program_is_not_replaced(self):
        t=self.launch(self.add());db=self.db();db[t['terminal']].update(status=None,argv=['/usr/bin/vim']);self.db(db)
        self.cli('recover','--apply');self.call('resume',t['id'],ok=False);self.assertEqual(len(self.calls('run')),1)
    def test_direct_launch_cannot_bypass_capacity_or_create_duplicate_queued_task(self):
        self.env['MAX_PARALLEL_WORKERS']='1';self.launch(self.add())
        self.call('direct','direct-worker',self.brief,cmd='mkworker',ok=False)
        ts=self.cli('list');self.assertEqual(len(ts),2);self.assertEqual(ts[1]['state'],'queued');self.assertFalse((self.home/'.herdr/worktrees/fixture/direct').exists())
        self.call('direct','direct-worker',self.brief,cmd='mkworker',ok=False);self.assertEqual(len(self.cli('list')),2);self.assertEqual(len(self.calls('run')),1)
    def test_cancel_lost_task_keeps_worktree_and_never_kills_processes(self):
        t=self.launch(self.add());self.finish_terminal(t);self.cli('recover','--apply');self.cli('cancel',t['id'])
        self.assertTrue(Path(t['worktree']).exists());self.assertFalse(self.calls('kill'));self.assertEqual(self.task(t['id'])['state'],'cancelled')
    def test_parallel_resumes_never_duplicate_a_lost_worker(self):
        t=self.launch(self.add());self.finish_terminal(t);self.cli('recover','--apply')
        def resume(_):return subprocess.run([BIN,'task','resume',t['id']],cwd=self.repo,env=self.env,text=True,capture_output=True,timeout=30)
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:results=list(pool.map(resume,range(2)))
        self.assertEqual(sum(r.returncode==0 for r in results),1);self.assertEqual(len(self.calls('run')),2)
    def test_cancel_cannot_race_a_launch_and_release_live_ownership(self):
        key=self.add()
        def invoke(command):return subprocess.run([BIN,'task',command,key],cwd=self.repo,env=self.env,text=True,capture_output=True,timeout=30)
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:list(pool.map(invoke,['start','cancel']))
        t=self.task(key)
        if t['state']=='cancelled':self.assertFalse(self.calls('run'))
        else:self.assertEqual(t['state'],'working');self.assertEqual(len(self.calls('run')),1)
    def test_changed_base_does_not_silently_retarget_a_queued_task(self):
        key=self.add();self.git('branch','other-base')
        self.call('start',key,env={'BASE':'other-base'},ok=False);self.assertFalse(self.calls('run'))
        self.assertEqual(self.task(key)['base'],'main')
    # Features: an integration branch with small slices, each reviewed and merged on its own.
    def feature(self,name='sber'):
        self.call('add',name,cmd='feature');return self.home/'.herdr/worktrees/fixture'/name
    def slice(self,branch,owned='a.txt',deps=(),into='sber'):
        args=['add','--branch',branch,'--name','w-'+branch,'--brief',self.brief,'--owns',owned,'--into',into]
        for d in deps:args.extend(['--depends-on',d])
        return self.cli(*args)['id']
    def land(self,t,wt):
        self.approve(t);self.git('-c','commit.gpgsign=false','merge','--no-ff','-m','slice',t['branch'],where=wt);self.cli('accept',t['id'])
    def test_slice_forks_from_and_targets_its_feature_branch(self):
        wt=self.feature();(wt/'plan.txt').write_text('plan\n');self.git('add','.',where=wt);self.git('-c','commit.gpgsign=false','commit','-qm','plan',where=wt)
        t=self.launch(self.slice('sber-client'));self.assertEqual(t['base'],'sber');self.assertEqual(t['into'],'sber')
        self.assertEqual(self.git('rev-parse','HEAD',where=t['worktree']),self.git('rev-parse','sber'));self.assertNotEqual(self.git('rev-parse','sber'),self.git('rev-parse','main'))
        runtime=json.loads((self.local/'state.json').read_text());self.assertEqual(runtime['sber-client']['base'],'sber')
        prompt=self.calls('run')[0][-1];self.assertIn('one slice of the feature sber',prompt);self.assertIn('base sber',prompt)
    def test_slices_merge_into_the_feature_and_release_dependent_slices_there(self):
        wt=self.feature();a=self.slice('sber-client');b=self.slice('sber-wire','b.txt',[a]);self.cli('start',b)
        t=self.launch(a);self.change(t);self.assertFalse(self.call('check','sber',cmd='feature',ok=False).stderr)
        self.approve(t);self.assertIn('APPROVED',self.call('sber-client',cmd='verdict').stdout)
        self.call('accept',a,ok=False)
        self.git('-c','commit.gpgsign=false','merge','--no-ff','-m','slice','sber-client',where=wt);self.cli('accept',a)
        second=self.task(b);self.assertEqual(second['state'],'working')
        self.assertEqual(self.git('rev-parse','HEAD',where=second['worktree']),self.git('rev-parse','sber'))
        self.assertEqual((self.repo/'a.txt').read_text(),'base\n');self.assertIn('NOT READY',self.call('check','sber',cmd='feature',ok=False).stdout)
        self.change(second,'b.txt');self.land(second,wt)
        self.assertIn('READY — sber@',self.call('check','sber',cmd='feature').stdout)
        listed=json.loads(self.call('list',cmd='feature').stdout)[0];self.assertEqual([x['state'] for x in listed['slices']],['merged','merged'])
    def test_feature_merge_goes_to_the_merger_only_when_every_slice_is_in(self):
        wt=self.feature();db=self.db();db['fixture-merger']={'address':'fixture-merger','name':'fixture-merger','state':'live','status':{'state':'idle','app':'claude-code'},'labels':{}};self.db(db)
        t=self.launch(self.slice('sber-client'));self.change(t);self.approve(t)
        self.call('merge','sber',cmd='feature',ok=False)
        self.call('sber-client',cmd='merge');sent=self.calls('send')[-1][-1]
        self.assertIn('merge sber-client into sber in '+str(wt),sent);self.assertIn('checked out in '+str(wt),sent)
        self.git('-c','commit.gpgsign=false','merge','--no-ff','-m','slice','sber-client',where=wt);self.cli('accept',t['id'])
        self.call('merge','sber',cmd='feature');sent=self.calls('send')[-1][-1]
        self.assertIn('merge feature sber into main in '+str(self.repo),sent);self.assertIn('checked out in '+str(self.repo),sent)
    def test_slice_and_feature_cleanup_check_their_own_targets(self):
        wt=self.feature();t=self.launch(self.slice('sber-client'));self.change(t)
        self.call('cleanup','sber',cmd='feature',ok=False);self.call('sber-client','w-sber-client',cmd='cleanup-worker',ok=False)
        self.land(t,wt);self.call('cleanup','sber',cmd='feature',ok=False)
        self.assertEqual(self.task(t['id'])['worktree'],t['worktree'])   # merged, the worktree still there: the path is shown
        self.call('sber-client','w-sber-client',cmd='cleanup-worker');self.assertFalse(Path(t['worktree']).exists())
        self.call('cleanup','sber',cmd='feature',ok=False);self.assertTrue(wt.exists())
        self.git('-c','commit.gpgsign=false','merge','--no-ff','-m','feature','sber')
        self.assertEqual(self.cli('list',cmd='feature')[0]['worktree'],str(wt))
        self.call('cleanup','sber',cmd='feature');self.assertFalse(wt.exists());self.assertEqual((self.repo/'a.txt').read_text(),'feature\n')
        f=self.cli('list',cmd='feature')[0];self.assertEqual(f['phase'],'merged');self.assertIsNone(f['worktree'])  # no path to a folder that is gone
        self.assertIsNone(self.task(t['id'])['worktree']);self.assertIsNone(next(x for x in self.cli('list') if x['id']==t['id'])['worktree'])  # the same for a finished task
        self.call('add','--branch','late','--name','w-late','--brief',self.brief,'--owns','a.txt','--into','sber',ok=False)
    def test_slice_targets_are_validated(self):
        self.call('add','--branch','x','--name','w-x','--brief',self.brief,'--owns','a.txt','--into','missing',ok=False)
        self.feature();plain=self.add('plain','c.txt')
        self.call('add','--branch','sber/part','--name','w-part','--brief',self.brief,'--owns','a.txt','--into','sber',ok=False)
        self.call('add','--branch','sber-part','--name','w-part','--brief',self.brief,'--owns','a.txt','--into','sber','--depends-on',plain,ok=False)
        self.call('add','sber',cmd='feature',ok=False);self.call('add','plain',cmd='feature',ok=False)
    def test_size_over_the_limit_warns_the_boss_but_does_not_block_review(self):
        self.env['MAX_SLICE_LINES']='3';self.feature();t=self.launch(self.slice('sber-client'))
        self.change(t,body='1\n2\n');r=self.report_as(t,'ready_for_review');self.assertFalse(r['size']['over']);self.assertNotIn('OVER',self.calls('send')[-1][-1])
        self.change(t,body='1\n2\n3\n4\n');r=self.report_as(t,'ready_for_review')
        self.assertTrue(r['size']['over']);self.assertEqual(r['size']['lines'],5);self.assertEqual(self.task(t['id'])['state'],'ready_for_review')
        self.assertIn('OVER MAX_SLICE_LINES=3',self.calls('send')[-1][-1]);self.assertRegex(self.calls('send')[-1][-1],r'OVER MAX_SLICE_LINES=3 by \d+%\. A warning, not a gate')
    def test_slice_reviewer_is_told_to_judge_the_slice_against_its_brief(self):
        self.feature();t=self.launch(self.slice('sber-client'));self.change(t);self.report_as(t,'ready_for_review')
        db=self.db();db[t['terminal']]['status']['state']='idle';self.db(db)
        self.call('sber-client',cmd='review-ok');self.call('sber-client',cmd='review',env={'HC_TERMINAL_ID':t['terminal']})
        prompt=self.calls('run')[-1][-1];self.assertIn('one slice of the feature sber',prompt);self.assertIn(t['brief'],prompt);self.assertIn('git diff sber...<branch>',prompt)
    # Native Herdr ownership: workers are children of the Boss, reviewers of their worker.
    def test_missing_or_dead_boss_fails_before_creating_a_worktree(self):
        wt=self.home/'.herdr/worktrees/fixture/direct';env=dict(self.env);env.pop('HC_TERMINAL_ID')
        r=subprocess.run([BIN,'mkworker','direct','w-direct',str(self.brief)],cwd=self.repo,env=env,text=True,capture_output=True)
        self.assertNotEqual(r.returncode,0);self.assertFalse(wt.exists());self.assertFalse(self.calls('run'))
        db=self.db();db['boss']['state']='finished';self.db(db)
        self.call('direct','w-direct',self.brief,cmd='mkworker',ok=False);self.assertFalse(wt.exists());self.assertFalse(self.calls('run'))
    def test_explicit_external_parent_is_supported(self):
        env=dict(self.env);env.pop('HC_TERMINAL_ID');env['FB_PARENT']='boss'
        r=subprocess.run([BIN,'mkworker','direct','w-direct',str(self.brief)],cwd=self.repo,env=env,text=True,capture_output=True)
        self.assertEqual(r.returncode,0,r.stderr);call=self.calls('run')[0];self.assertEqual(call[call.index('--parent')+1],'boss')
    def ready(self):
        t=self.launch(self.add());self.change(t);self.report_as(t,'ready_for_review')
        db=self.db();db[t['terminal']]['status']['state']='idle';db[t['terminal']]['labels'].update({'herdr.space':'worker-space','herdr.tab':'worker-tab'});self.db(db)
        self.call('feature',cmd='review-ok');return t
    def test_reviewer_is_a_child_of_the_recorded_worker_in_a_pane_beside_it(self):
        t=self.ready();self.call('feature',cmd='review');call=self.calls('run')[-1]
        self.assertEqual(call[call.index('--parent')+1],t['terminal']);self.assertIn('--outlive-parent',call);self.assertNotIn('--no-parent',call)
        self.assertEqual(call[call.index('--cwd')+1],t['worktree']);self.assertIn('lexa.role=reviewer',call)
        panes=self.panes(self.layout());self.assertEqual(panes[panes.index(t['terminal'])+1],[v for v in self.db().values() if v['name']=='fixture-review-feature'][0]['address'])
        self.assertTrue(any('herdr.space=worker-space' in c and 'herdr.tab=worker-tab' in c for c in self.calls('label')))
        self.call('feature',cmd='review',ok=False)
    def test_replacement_reviewer_takes_the_previous_reviewers_pane(self):
        t=self.ready();self.call('feature',cmd='review');first=self.calls('run')[-1];old=[k for k,v in self.db().items() if v['name']=='fixture-review-feature'][0]
        self.change(t,body='second\n');self.report_as(t,'ready_for_review');self.call('feature',cmd='review-ok');self.call('feature',cmd='review')
        new=[k for k,v in self.db().items() if v['name']=='fixture-review-feature'];self.assertEqual(len(new),1)
        panes=self.panes(self.layout());self.assertIn(self.db()[new[0]]['address'],panes);self.assertEqual(len(panes),2);self.assertTrue(self.calls('kill'))
    def test_dead_or_unknown_worker_keeps_the_previous_reviewer_and_report(self):
        t=self.ready();report=self.local/'reviews/review-feature.md';report.write_text('Keep this report')
        self.finish_terminal(t);runs=len(self.calls('run'));self.call('feature',cmd='review',ok=False)
        self.assertEqual(report.read_text(),'Keep this report');self.assertEqual(len(self.calls('run')),runs);self.assertFalse(self.calls('kill'));self.assertFalse(self.calls('rm'))
    def test_merger_and_dev_server_are_independent_terminals(self):
        conf=self.conf;conf.write_text(conf.read_text()+'DEV_CMD=(fixture-dev --port 1)\n')
        self.call(cmd='team-up');runs=self.calls('run');self.assertEqual(len(runs),2)
        for call in runs:self.assertIn('--no-parent',call);self.assertIn('--keep',call);self.assertNotIn('--parent',call)
        self.assertEqual([t['name'] for t in self.layout()['spaces'][0]['tabs']],['merge','dev'])
        self.call(cmd='team-up');self.assertEqual(len(self.calls('run')),2)
    def test_playbook_ships_with_the_program_and_the_skill_only_points_to_it(self):
        def run(*a):return subprocess.run([BIN,*map(str,a)],cwd=self.root,env=self.env,text=True,capture_output=True)
        boss=run('playbook');self.assertEqual(boss.returncode,0);self.assertIn('Slice every feature',boss.stdout);self.assertNotIn('$F/',boss.stdout)
        self.assertIn('Durable tasks',run('playbook','tasks').stdout);self.assertIn('WORKER_CMD=',run('playbook','config').stdout);self.assertNotEqual(run('playbook','nope').returncode,0)
        skills=self.root/'agent-skills';r=run('install-skill',skills);self.assertEqual(r.returncode,0,r.stderr)
        stub=(skills/'SKILL.md').read_text();self.assertIn('name: lexa-flow',stub);self.assertIn('lf playbook',stub);self.assertNotIn('Slice every feature',stub)
        self.assertIn('already up to date',run('install-skill',skills).stdout)
        (skills/'SKILL.md').write_text('---\nname: something-else\n---\n');self.assertNotEqual(run('install-skill',skills).returncode,0)
        self.assertEqual(run('install-skill','--force',skills).returncode,0);self.assertEqual((skills/'SKILL.md').read_text(),stub)
        r=run('install-skill','claude');self.assertEqual(r.returncode,0,r.stderr);self.assertEqual((self.home/'.claude/skills/lexa-flow/SKILL.md').read_text(),stub)
        self.assertNotEqual(run('install-skill').returncode,0)  # outside a repository there is no project to install into
    def test_skill_is_installed_into_one_project_without_touching_its_history(self):
        r=self.call(cmd='install-skill');self.assertIn('other projects are not affected',r.stdout)
        skill=self.repo/'.claude/skills/lexa-flow/SKILL.md';self.assertIn('lf playbook',skill.read_text())
        self.assertFalse((self.home/'.claude/skills').exists());self.assertEqual(self.git('status','--porcelain'),'?? .lexa-flow/')   # the project's config, not the skill
        self.call(cmd='install-skill');self.assertEqual((self.repo/'.git/info/exclude').read_text().count('lexa-flow'),1)
        t=self.launch(self.add());self.assertFalse((Path(t['worktree'])/'.claude').exists())
        self.call('--remove',cmd='install-skill');self.assertFalse(skill.exists());self.assertIn('no lexa-flow skill',self.call('--remove',cmd='install-skill').stdout)
    def test_review_without_a_verdict_is_not_a_round_and_any_reviewer_program_works(self):
        conf=self.conf;conf.write_text(conf.read_text()+'MAX_REVIEW_ROUNDS=1\nREVIEWER_MODEL=none\nREVIEWER_CMD=(other-reviewer --flag)\n')
        t=self.ready();self.call('feature',cmd='review');call=self.calls('run')[-1]
        self.assertEqual(call[call.index('other-reviewer'):-1],['other-reviewer','--flag']);self.assertNotIn('--add-dir',call);self.assertIn('Review the branch feature',call[-1])
        # the reviewer died without a report: the retry is still round 1, within the limit of 1
        out=self.call('feature',cmd='review-ok').stdout;self.assertIn('round 1',out);self.assertIn('lf babysit w-feature',out);self.call('feature',cmd='review')
        head=self.git('rev-parse','HEAD',where=t['worktree']);(self.local/'reviews/review-feature.md').write_text('feature@'+head+': CHANGES REQUESTED — x\n')
        r=self.call('feature',cmd='review-ok',ok=False);self.assertEqual(r.returncode,3);self.assertIn('round 2',r.stderr)
    def test_brief_of_an_unstarted_task_can_be_replaced(self):
        a=self.add('one');b=self.add('two','b.txt',[a]);new=self.root/'new.md';new.write_text('Clearer brief.')
        self.cli('brief',b,'--file',new);self.assertEqual(Path(self.task(b)['brief']).read_text(),'Clearer brief.')
        self.launch(a);r=self.call('brief',a,'--file',new,ok=False);self.assertIn('lf send',r.stderr)
    def test_role_names_work_with_and_without_the_suffix(self):
        for name in ['slice-worker','slice-worker.md','boss']:
            self.assertEqual(subprocess.run([BIN,'roles',name],env=self.env,capture_output=True).returncode,0,name)
    def test_slice_depth_is_a_project_setting(self):
        self.assertIn('Slicing: normal',self.call(cmd='status').stdout);self.assertIn('400 changed lines',self.call(cmd='status').stdout)
        out=self.call(cmd='status',env={'SLICE_DEPTH':'fine'}).stdout;self.assertIn('Slicing: fine',out);self.assertIn('150 changed lines',out)
        out=self.call(cmd='status',env={'SLICE_DEPTH':'coarse','MAX_SLICE_LINES':'1000'}).stdout;self.assertIn('Slicing: coarse',out);self.assertIn('1000 changed lines',out)
        self.assertIn('no size warning',self.call(cmd='status',env={'SLICE_DEPTH':'off'}).stdout)
        self.assertIn('SLICE_DEPTH must be one of',self.call(cmd='status',env={'SLICE_DEPTH':'deep'},ok=False).stderr)
        self.env['SLICE_DEPTH']='fine';self.feature();t=self.launch(self.slice('sber-client'));self.assertIn('about 150 changed lines',self.calls('run')[0][-1])
        self.change(t,body='x\n'*200);self.assertEqual(self.report_as(t,'ready_for_review')['size']['limit'],150)
    def test_any_agent_program_can_play_each_role(self):
        conf=self.conf;base=conf.read_text()
        def review(extra):
            conf.write_text(base+extra);t=self.ready() if not hasattr(self,'_t') else self._t;self._t=t
            self.call('feature',cmd='review-ok');self.call('feature',cmd='review');c=self.calls('run')[-1];return c[c.index('env')+4:]
        c=review('');self.assertEqual(c[:6],['codex','--no-daemon','-s','workspace-write','-a','never']);self.assertEqual(c[6],'-m');self.assertEqual(c[8],'--add-dir');self.assertIn('Review the branch',c[-1])
        c=review('REVIEWER_CMD=(env X=1 /opt/bin/claude --permission-mode auto)\nREVIEWER_MODEL=claude-opus-5-5\n')
        self.assertEqual(c[:7],['env','X=1','/opt/bin/claude','--permission-mode','auto','--model','claude-opus-5-5']);self.assertIn('Review the branch',c[7]);self.assertEqual(c[8],'--add-dir')
        c=review('REVIEWER_CMD=(claude)\n');self.assertIn('Review the branch',c[1]);self.assertNotIn('--model',c)
        c=review('REVIEWER_CMD=(wrapper.sh)\nREVIEWER_HARNESS=codex\nREVIEWER_MODEL=gpt-x\n');self.assertEqual(c[:3],['wrapper.sh','-m','gpt-x'])
        c=review('REVIEWER_CMD=(my-agent --out {reviews} --prompt {prompt} --yes)\n');self.assertEqual(c[0:2],['my-agent','--out']);self.assertTrue(c[2].endswith('/reviews'));self.assertIn('Review the branch',c[4]);self.assertEqual(c[5:],['--yes'])
        conf.write_text(base+'WORKER_CMD=(my-agent run --task {prompt} --yes)\nREVIEWER_HARNESS=other\n')
        out=self.call(cmd='status').stdout;self.assertIn('Agents: worker other (my-agent run',out);self.assertIn('reviewer other',out)
        self.launch(self.add('second','b.txt'));c=self.calls('run')[-1];i=c.index('my-agent');self.assertEqual(c[i:i+3],['my-agent','run','--task']);self.assertEqual(c[i+4:],['--yes'])
        conf.write_text(base+'WORKER_HARNESS=gemini\n');self.assertIn('WORKER_HARNESS must be claude, codex or other',self.call(cmd='status',ok=False).stderr)
    def test_merge_wait_reports_what_git_says_and_the_team_can_be_stopped(self):
        self.env['LEXA_FLOW_TEST_FAST']='1';self.call(cmd='team-up');t=self.launch(self.add());self.change(t);self.approve(t)
        def merger(state):
            db=self.db();m=next(k for k,v in db.items() if v.get('name')=='fixture-merger');db[m]['status']['state']=state;self.db(db)
        merger('idle')
        r=self.call('--wait','feature',cmd='merge',ok=False);self.assertEqual(r.returncode,1);self.assertIn('NOT MERGED',r.stdout)
        self.git('merge','--no-ff','-m','merge','feature');r=self.call('--wait','feature',cmd='merge');self.assertIn('MERGED: feature is in main',r.stdout)
        merger('working')
        self.assertIn('is working',self.call(cmd='team-down',ok=False).stderr)
        self.assertIn('fixture-merger: stopped and removed',self.call('--force',cmd='team-down').stdout);self.assertNotIn('fixture-merger',[v.get('name') for v in self.db().values()])
        self.assertIn('no watchdog is running',self.call('--stop',cmd='watch').stdout)
        w=subprocess.Popen([BIN,'watch'],cwd=self.repo,env=self.env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        for _ in range(50):
            if (self.local/'watch.pid').exists():break
            time.sleep(0.1)
        self.assertIn('watchdog stopped',self.call('--stop',cmd='watch').stdout);self.assertEqual(w.wait(timeout=5),0,'a stopped watchdog is not a failed command')
        time.sleep(1)  # a fake hc the watchdog had just started may still be writing its call log
    # ---- helpers for the agent-watching commands ----
    def term(self,name,**kw):
        """Change a fake terminal: state='finished', status='idle', screen='…', turn=3, idle_min=11, after_send={…}."""
        db=self.db();key=next(k for k,v in db.items() if name in [k,v.get('name')]);t=db[key]
        if 'status' in kw:t['status']['state']=kw.pop('status')
        if 'idle_min' in kw:t['status_ms']=int(time.time()*1000)-kw.pop('idle_min')*60000
        t.update(kw);self.db(db);return key
    def run_cmd(self,cmd,*args,env=None):
        return subprocess.run([BIN,cmd,*map(str,args)],cwd=self.repo,env={**self.env,'LEXA_FLOW_TEST_FAST':'1',**(env or {})},text=True,capture_output=True,timeout=60)
    def reviewing(self):
        t=self.ready();self.call('feature',cmd='review');return t,'fixture-review-feature'
    def write_review(self,t,verdict):
        head=self.git('rev-parse','HEAD',where=t['worktree'])
        (self.local/'reviews/review-feature.md').write_text('feature@'+head+': '+verdict+' — fixture\n');return head

    def test_trust_dialog_of_a_new_worktree_is_accepted_for_each_agent_program(self):
        del self.env['LEXA_FLOW_NO_TRUST'];self.env['LEXA_FLOW_TEST_FAST']='1';self.env['HC_NEW_STATUS']='blocked';self.env['MAX_PARALLEL_WORKERS']='4'
        # Claude Code: the cursor starts on "No, exit", so it must move before Enter
        self.env['HC_NEW_SCREEN']='Do you trust the files in this folder?\n❯ No, exit\n  Yes, I trust this folder\n'
        t=self.launch(self.add('one'));keys=[c[1:] for c in self.calls('keys')];self.assertEqual(keys,[[t['terminal'],'down'],[t['terminal'],'enter']])
        # Codex: one Enter
        self.env['HC_NEW_SCREEN']='Do you trust the contents of this directory?\n> 1. Trust this folder and continue\n'
        t=self.launch(self.add('two','b.txt'));self.assertEqual([c[1:] for c in self.calls('keys')][2:],[[t['terminal'],'enter']])
        # a Claude reviewer: Claude asks about the report folder it gets with --add-dir, after the worktree itself
        self.env['HC_NEW_SCREEN']='Do you trust the files in this folder?\n❯ No, exit\n  Yes, I trust this folder\n'
        self.env['HC_NEXT_SCREEN']='|||Adding a new directory:\n❯ No, exit\n  Yes, add it\n'
        t=self.launch(self.add('four','d.txt'));self.assertEqual([c[2] for c in self.calls('keys')][3:],['down','enter','down','enter']);del self.env['HC_NEXT_SCREEN']
        self.assertEqual(self.db()[t['terminal']]['status']['state'],'working')
        # no dialog, the agent is already working: nothing is pressed
        self.env['HC_NEW_STATUS']='working';self.env['HC_NEW_SCREEN']=''
        self.launch(self.add('three','c.txt'));self.assertEqual(len(self.calls('keys')),7)
    def test_merge_wait_reports_only_after_the_merger_has_finished_its_checks(self):
        self.call(cmd='team-up');t=self.launch(self.add());self.change(t);self.approve(t);self.term('fixture-merger',status='idle',turn=1)
        fast={**self.env,'LEXA_FLOW_TEST_FAST':'1'}
        p=subprocess.Popen([BIN,'merge','--wait','feature'],cwd=self.repo,env=fast,text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        for _ in range(100):
            if any('Command: merge feature' in c[2] for c in self.calls('send')):break
            time.sleep(0.05)
        # the merger has merged and is now running the checks: this is not MERGED yet
        self.term('fixture-merger',status='working',turn=2);self.git('-c','commit.gpgsign=false','merge','--no-ff','-m','merge','feature')
        time.sleep(1.5);self.assertIsNone(p.poll(),'merge --wait must wait for the checks after the merge')
        # the checks failed and the merger undid its merge
        self.git('reset','-q','--keep','ORIG_HEAD');self.term('fixture-merger',status='idle',screen='● NOT MERGED — checks failed after merge: 2 tests\n')
        out,_=p.communicate(timeout=30);self.assertEqual(p.returncode,1);self.assertIn('NOT MERGED — checks failed after merge: 2 tests',out)
        # the second attempt passes: the merger's own line with its checks is shown
        self.term('fixture-merger',status='idle',turn=2);self.call('approve' if False else 'feature',cmd='verdict')
        p=subprocess.Popen([BIN,'merge','--wait','feature'],cwd=self.repo,env=fast,text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        for _ in range(100):
            if sum('Command: merge feature' in c[2] for c in self.calls('send'))==2:break
            time.sleep(0.05)
        self.git('-c','commit.gpgsign=false','merge','--no-ff','-m','merge','feature');self.term('fixture-merger',status='idle',turn=3,screen='● MERGED abc1234 — checks: 31 tests OK\n')
        out,_=p.communicate(timeout=30);self.assertEqual(p.returncode,0,out);self.assertIn('MERGED: feature is in main',out);self.assertIn('merger: MERGED abc1234 — checks: 31 tests OK',out)
    def test_project_kind_gives_each_role_its_hints_and_no_kind_gives_none(self):
        self.launch(self.add('plain'));self.assertNotIn('Hints for this kind of project',self.calls('run')[0][-1])
        self.assertIn('Kind: not set',self.call(cmd='status').stdout)
        conf=self.conf;conf.write_text(conf.read_text()+'PROJECT_KIND=(web cli)\n')
        self.assertIn('Kind: web, cli',self.call(cmd='status').stdout)
        t=self.launch(self.add('feature','b.txt'));prompt=self.calls('run')[1][-1]
        self.assertIn('## Hints for this kind of project (web, cli)',prompt);self.assertIn('not rules',prompt);self.assertIn('you decide',prompt)
        self.assertIn('a phone width (about 375 px)',prompt);self.assertIn('Exit code 0 only on success',prompt)   # worker hints of both kinds
        self.assertNotIn('look for XSS',prompt);self.assertNotIn('Cut along the request path',prompt)             # not the reviewer's or the Boss's
        self.assertLess(prompt.index('## Hints for this kind'),prompt.index('Fixture bounded task'))
        self.change(t,file='b.txt');self.report_as(t,'ready_for_review');self.term(t['terminal'],status='idle');self.call('feature',cmd='review-ok');self.call('feature',cmd='review')
        review=self.calls('run')[2][-1];self.assertIn('look for XSS',review);self.assertNotIn('a phone width (about 375 px)',review)
        # a scalar with spaces works too; the config can turn the hints off again
        conf.write_text(conf.read_text().replace('PROJECT_KIND=(web cli)','PROJECT_KIND="web  backend"'));self.assertIn('Kind: web, backend',self.call(cmd='status').stdout)
    def test_unknown_kind_is_refused_and_a_kind_of_your_own_works(self):
        conf=self.conf;base=conf.read_text()
        conf.write_text(base+'PROJECT_KIND=(web gamedev)\n');r=self.run_cmd('status');self.assertNotEqual(r.returncode,0)
        self.assertIn('no hints for the kind "gamedev"',r.stderr);self.assertIn('web, backend, mobile, cli, library, data, desktop, infra, extension',r.stderr);self.assertIn('hints/gamedev.md',r.stderr)
        conf.write_text(base+'PROJECT_KIND=(../../etc)\n');self.assertNotEqual(self.run_cmd('status').returncode,0)
        own=self.home/'.config/lexa-flow/hints';own.mkdir(parents=True,exist_ok=True);(own/'gamedev.md').write_text('# gamedev — games\n\n- Keep the frame rate steady.\n')
        conf.write_text(base+'PROJECT_KIND=(gamedev)\n');out=self.call(cmd='hints').stdout;self.assertIn('gamedev',out);self.assertIn('your own',out);self.assertIn('games',out)
        t=self.launch(self.add());self.assertIn('### gamedev\n- Keep the frame rate steady.',self.calls('run')[0][-1])  # no role sections: the whole file
    def test_boss_edits_a_project_copy_of_the_hints(self):
        conf=self.conf;conf.write_text(conf.read_text()+'PROJECT_KIND=(web)\n')
        out=self.call(cmd='hints').stdout;self.assertIn('built in',out);self.assertIn('sites and web apps',out);self.assertIn('Other kinds:',out);self.assertIn('extension',out)
        show=self.call('show',cmd='hints').stdout;self.assertIn('## Boss',show);self.assertIn('## Reviewer',show);self.assertIn('hints copy',show)
        self.assertIn('## Worker',self.call('show','cli',cmd='hints').stdout)
        self.assertIn('uses the built in text unchanged',self.call('diff','web',cmd='hints').stdout)
        copy=self.repo/'.lexa-flow/hints/web.md';r=self.call('copy','web',cmd='hints');self.assertEqual(r.stdout.strip(),str(copy));self.assertIn('edit this copy',r.stderr);self.assertTrue(copy.is_file())
        self.assertIn('is the same as',self.call('diff','web',cmd='hints').stdout);r=self.call('copy','web',cmd='hints');self.assertEqual(r.stdout.strip(),str(copy));self.assertIn('already exists',r.stderr)
        text=copy.read_text().replace('- Look at the result in a real browser','- PROJECT RULE OF THUMB: desktop only, this is an internal tool. Look at the result in a real browser');copy.write_text(text)
        diff=self.call('diff','web',cmd='hints').stdout;self.assertIn('+- PROJECT RULE OF THUMB',diff);self.assertIn('-- Look at the result in a real browser',diff)
        self.assertIn('web (project copy)',self.call(cmd='status').stdout);self.assertIn('project copy',self.call(cmd='hints').stdout)
        self.launch(self.add());self.assertIn('PROJECT RULE OF THUMB',self.calls('run')[0][-1])
        self.assertIn('uses the built in web hints again',self.call('reset','web',cmd='hints').stdout);self.assertFalse(copy.exists());self.assertFalse(copy.parent.exists())
        self.assertIn('has no project copy',self.call('reset','web',cmd='hints').stdout)
        for bad in (['copy'],['copy','nope'],['nonsense']):self.assertNotEqual(self.run_cmd('hints',*bad).returncode,0)
        conf.write_text(conf.read_text().replace('PROJECT_KIND=(web)\n',''));self.assertIn('has no kind',self.call(cmd='hints').stdout)
        out=self.call('show',cmd='hints').stdout;self.assertIn('no PROJECT_KIND yet',out);self.assertIn('extension',out);self.assertIn('hints show <kind>',out)  # the first run asks before a kind is set
    def test_oversized_hints_are_reported_but_still_used(self):
        conf=self.conf;conf.write_text(conf.read_text()+'PROJECT_KIND=(web)\nMAX_HINT_KB=1\n')
        for out in (self.call(cmd='status').stdout,self.call(cmd='hints').stdout):
            self.assertRegex(out,r'warning: the web hints \(built in\) are \d\.\d KB, over MAX_HINT_KB=1');self.assertIn('hints copy web',out)
        r=self.call('start',self.add());self.assertIn('note: the web hints',r.stderr);self.assertIn('a phone width',self.calls('run')[0][-1])  # a warning, not a refusal
        self.call('copy','web',cmd='hints');out=self.call(cmd='status').stdout;self.assertIn('shorten that file',out);self.assertIn('.lexa-flow/hints/web.md',out)
        (self.repo/'.lexa-flow/hints/web.md').write_text('# web — short\n\n## Worker\n- One hint.\n');self.assertNotIn('warning',self.call(cmd='status').stdout)
        conf.write_text(conf.read_text().replace('MAX_HINT_KB=1','MAX_HINT_KB=0'));self.call('reset','web',cmd='hints');self.assertNotIn('warning',self.call(cmd='status').stdout)
    def test_output_cut_short_by_a_pipe_ends_quietly(self):
        self.launch(self.add())
        p=subprocess.Popen([BIN,'status'],cwd=self.repo,env=self.env,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        p.stdout.readline();p.stdout.close();err=p.stderr.read().decode();p.wait(timeout=30)   # what `lf status | head -1` does
        self.assertNotIn('panicked',err);self.assertNotIn('Broken pipe',err)
    def test_later_reviewers_get_the_earlier_rounds_and_the_boss_gets_them_as_a_set(self):
        def boss_got():return [c[2] for c in self.calls('send') if c[1]=='boss'][-1]
        def round_(body):
            self.change(t,body=body);self.report_as(t,'ready_for_review');self.term(t['terminal'],status='idle');got=boss_got()
            self.call('feature',cmd='review-ok');self.call('feature',cmd='review');prompt=self.calls('run')[-1][-1]
            head=self.git('rev-parse','HEAD',where=t['worktree'])
            (self.local/'reviews/review-feature.md').write_text('findings\nfeature@'+head+': CHANGES REQUESTED — misses the '+body.strip()+' path\n')
            return got,prompt,head
        t=self.launch(self.add())
        got,first,sha1=round_('create\n');self.assertNotIn('Review rounds so far',got);self.assertNotIn('review round',first);self.assertNotIn('Earlier reports',first)
        got,second,sha2=round_('delete\n')
        self.assertIn('Review rounds so far: 1, 1 asked for changes:\n  round 1: feature@'+sha1+': CHANGES REQUESTED — misses the create path',got);self.assertNotIn('Before you allow',got)
        kept=self.local/'reviews'/('review-feature.'+sha1+'.md');self.assertTrue(kept.exists())
        self.assertIn('This is review round 2 of this branch.',second);self.assertIn('- round 1: '+str(kept)+' — feature@'+sha1+': CHANGES REQUESTED — misses the create path',second)
        self.assertIn('`git diff '+sha1+'..'+sha2[:7]+'` is what the worker changed since',second);self.assertIn('Review the fixes themselves as new code',second);self.assertIn('`Pattern: ',second)
        # The third report shows both rounds, the reviewer's own Pattern line, and the question to answer first.
        (self.local/'reviews/review-feature.md').write_text('findings\n**Pattern: every round finds one more lifecycle path without cleanup**\n\nfeature@'+sha2+': CHANGES REQUESTED — misses the delete path\n')
        got,third,sha3=round_('disable\n')
        self.assertIn('Review rounds so far: 2, 2 asked for changes:',got);self.assertIn('  round 2: feature@'+sha2+': CHANGES REQUESTED — misses the delete path',got)
        self.assertIn('  the last reviewer: Pattern: every round finds one more lifecycle path without cleanup',got);self.assertIn('Before you allow round 3: read these as a set.',got)
        self.assertIn('This is review round 3',third);self.assertIn('- round 2: ',third);self.assertIn('`git diff '+sha2+'..'+sha3[:7]+'`',third)
        # At the limit the refusal carries the same set, so the Boss's message to the user can name the pattern.
        self.change(t,body='again\n');self.report_as(t,'ready_for_review');self.term(t['terminal'],status='idle')
        r=self.call('feature',cmd='review-ok',ok=False,env={'MAX_REVIEW_ROUNDS':'3'});self.assertEqual(r.returncode,3)
        self.assertIn('this would be review round 4 (limit 3)',r.stderr);self.assertIn('what will be different',r.stderr);self.assertIn('Review rounds so far: 3, 3 asked for changes:',r.stderr);self.assertIn('  round 3: feature@'+sha3,r.stderr)
        self.assertEqual(self.call('--force','feature',cmd='review-ok',env={'MAX_REVIEW_ROUNDS':'3'}).returncode,0)
    def test_reviews_of_an_earlier_branch_with_the_same_name_are_not_this_branchs_rounds(self):
        (self.local/'reviews').mkdir(parents=True,exist_ok=True);(self.local/'reviews/review-feature.abc1234.md').write_text('feature@abc1234: CHANGES REQUESTED — an old life of this name\n')
        t=self.launch(self.add());self.change(t);self.report_as(t,'ready_for_review');self.term(t['terminal'],status='idle')
        self.assertNotIn('Review rounds so far',[c[2] for c in self.calls('send') if c[1]=='boss'][-1])
        self.call('feature',cmd='review-ok');self.call('feature',cmd='review');self.assertNotIn('Earlier reports',self.calls('run')[-1][-1])
    def test_roles_ask_for_a_complete_review_and_for_fixing_the_kind_of_mistake(self):
        t=self.launch(self.add());worker=self.calls('run')[-1][-1]
        self.assertIn('fix the kind, not the example',worker);self.assertIn('do not patch once more',worker)
        self.change(t);self.report_as(t,'ready_for_review');self.term(t['terminal'],status='idle');self.call('feature',cmd='review-ok');self.call('feature',cmd='review')
        reviewer=self.calls('run')[-1][-1];self.assertIn('Be complete: this review should be the last one',reviewer);self.assertIn('a `Coverage` section',reviewer)
        # A review that needs the running app gets the branch's port; the reviewer has none of its own.
        self.assertIn('the port of this branch is '+t['port']+'. If the app already answers there',reviewer);self.assertIn('Do not judge the branch by the main dev server: it runs main.',reviewer)
        boss=self.call('boss',cmd='playbook').stdout;self.assertIn('Read the rounds as a set',boss);self.assertIn('what will be different in the next round',boss)
    def test_the_reviewer_of_the_round_before_goes_on_until_a_new_one_is_due(self):
        self.env['REVIEWER_KEEP_ROUNDS']='3';t=self.launch(self.add());rev='fixture-review-feature'
        def round_(body,*flags,env=None,verdict='CHANGES REQUESTED'):
            self.change(t,body=body);self.report_as(t,'ready_for_review');self.term(t['terminal'],status='idle')
            self.call(*flags,'feature',cmd='review-ok');runs,sends=len(self.calls('run')),len([c for c in self.calls('send') if c[1]==rev])
            out=self.call('feature',cmd='review',env=env).stdout;head=self.git('rev-parse','HEAD',where=t['worktree'])
            if verdict:(self.local/'reviews/review-feature.md').write_text('findings\nfeature@'+head+': '+verdict+' — '+body.strip()+'\n')
            if rev in [v.get('name') for v in self.db().values()]:self.term(rev,status='done')  # what hc calls an agent whose turn ended
            started=len(self.calls('run'))-runs;told=[c[2] for c in self.calls('send') if c[1]==rev][sends:]
            return out,started,told,head
        address=lambda:next(k for k,v in self.db().items() if v.get('name')==rev)
        out,started,told,sha1=round_('one\n');self.assertEqual((started,told),(1,[]));first=address()
        # Rounds 2 and 3: the same reviewer, in its terminal, with the round's task; nothing is started or closed.
        out,started,told,sha2=round_('two\n');self.assertEqual((started,len(told)),(0,1));self.assertEqual(address(),first);self.assertFalse(self.calls('kill'))
        self.assertIn('Next round of your review, in this same terminal.',told[0]);self.assertIn('Review the branch feature at HEAD '+sha2[:7],told[0])
        self.assertIn('This is review round 2 of this branch.',told[0]);self.assertIn('`git diff '+sha1+'..'+sha2[:7]+'`',told[0])
        self.assertIn('the reviewer of the round before, its round 2 of 3; round 2',out);self.assertTrue((self.local/'reviews'/('review-feature.'+sha1+'.md')).exists())
        self.assertEqual(json.loads((self.local/'state.json').read_text())['feature']['review_sha'],sha2[:7])
        out,started,told,sha3=round_('three\n');self.assertEqual((started,len(told)),(0,1));self.assertIn('its round 3 of 3; round 3',out)
        # Round 4: it has served its rounds, so a new reader takes its pane and gets the earlier reports.
        out,started,told,sha4=round_('four\n','--force');self.assertEqual((started,told),(1,[]));self.assertNotEqual(address(),first)
        self.assertIn('a new reviewer: the previous reviewer has served its rounds (REVIEWER_KEEP_ROUNDS)',out);self.assertIn('- round 3: ',self.calls('run')[-1][-1])
        second=address()
        # The Boss can ask for a new reader at any round; without the flag the next round is the same reviewer's again.
        out,started,told,_=round_('five\n','--force','--fresh');self.assertEqual((started,told),(1,[]));self.assertIn('a new reviewer: the Boss asked for a fresh reviewer',out);third=address();self.assertNotEqual(third,second)
        out,started,told,_=round_('six\n','--force');self.assertEqual((started,len(told)),(0,1));self.assertEqual(address(),third)
        # A reviewer that is busy, gone or left no verdict is replaced; REVIEWER_KEEP_ROUNDS=1 is a new reviewer every round.
        self.change(t,body='seven\n');self.report_as(t,'ready_for_review');self.term(t['terminal'],status='idle');self.term(rev,status='working')
        self.call('--force','feature',cmd='review-ok');out=self.call('feature',cmd='review').stdout;self.assertIn('a new reviewer: the previous reviewer is busy or blocked',out)
        self.write_review(t,'CHANGES REQUESTED');self.term(rev,status='idle',state='finished')
        out,started,told,_=round_('eight\n','--force');self.assertEqual((started,told),(1,[]));self.assertIn('a new reviewer: the previous reviewer is gone',out)
        out,started,told,_=round_('nine\n','--force',env={'REVIEWER_KEEP_ROUNDS':'1'});self.assertEqual((started,told),(1,[]));self.assertNotIn('a new reviewer:',out)
        out,started,told,_=round_('ten\n','--force',verdict=None);self.assertEqual((started,len(told)),(0,1))
        self.report_as(t,'ready_for_review');self.term(t['terminal'],status='idle');self.term(rev,status='idle');self.call('--force','feature',cmd='review-ok')
        out=self.call('feature',cmd='review').stdout;self.assertIn('a new reviewer: the previous reviewer did not finish its round',out)
    def test_by_default_every_round_gets_a_new_reviewer(self):
        t=self.launch(self.add());self.change(t);self.report_as(t,'ready_for_review');self.term(t['terminal'],status='idle')
        self.call('feature',cmd='review-ok');self.call('feature',cmd='review');self.write_review(t,'CHANGES REQUESTED');self.term('fixture-review-feature',status='done')
        self.change(t,body='fixed\n');self.report_as(t,'ready_for_review');self.term(t['terminal'],status='idle');self.call('feature',cmd='review-ok')
        out=self.call('feature',cmd='review').stdout;self.assertEqual(len([c for c in self.calls('run') if 'lexa.role=reviewer' in c]),2)
        self.assertFalse([c for c in self.calls('send') if c[1]=='fixture-review-feature']);self.assertNotIn('a new reviewer:',out);self.assertIn('This is review round 2',self.calls('run')[-1][-1])
    def test_a_reviewer_whose_program_ends_at_start_is_not_a_started_review(self):
        t=self.launch(self.add());self.change(t);self.report_as(t,'ready_for_review');self.term(t['terminal'],status='idle');self.call('feature',cmd='review-ok')
        dead={'HC_NEW_STATE':'finished','HC_NEW_SCREEN':'Error loading config.toml: invalid transport\n','LEXA_FLOW_TEST_FAST':'1'}
        r=self.call('feature',ok=False,env=dead,cmd='review');self.assertEqual(r.returncode,1)
        self.assertIn("the reviewer's program ended right after it started: no review of feature@",r.stderr);self.assertIn('  Error loading config.toml: invalid transport',r.stderr)
        self.assertIn('Its command is REVIEWER_CMD',r.stderr);self.assertIn('lf task report <ID> --state blocked',r.stderr)
        self.assertNotIn('fixture-review-feature',[v.get('name') for v in self.db().values()])   # its terminal is removed
        # Neither the round nor the permission was used: the same command works once the reviewer starts.
        out=self.call('feature',env={'LEXA_FLOW_TEST_FAST':'1'},cmd='review').stdout;self.assertIn('round 1',out);self.assertNotIn('This is review round',self.calls('run')[-1][-1])
    def test_the_same_report_after_another_one_is_a_new_report(self):
        t=self.launch(self.add());self.change(t)
        self.assertEqual(self.report_as(t,'ready_for_review')['state'],'ready_for_review');sent=len(self.calls('send'))
        self.assertEqual(self.report_as(t,'ready_for_review')['state'],'ready_for_review');self.assertEqual(len(self.calls('send')),sent)   # a plain repeat: nothing new
        self.assertEqual(self.report_as(t,'blocked')['state'],'blocked');sent=len(self.calls('send'))
        r=self.report_as(t,'ready_for_review');self.assertEqual(r['state'],'ready_for_review');self.assertEqual(self.task(t['id'])['state'],'ready_for_review')
        self.assertEqual(len(self.calls('send')),sent+1);self.assertIn('ready_for_review',self.calls('send')[-1][-1])
    def test_a_kept_reviewer_that_cannot_be_reached_is_replaced(self):
        self.env['REVIEWER_KEEP_ROUNDS']='3';t=self.launch(self.add());self.change(t);self.report_as(t,'ready_for_review');self.term(t['terminal'],status='idle')
        self.call('feature',cmd='review-ok');self.call('feature',cmd='review');self.write_review(t,'CHANGES REQUESTED');self.term('fixture-review-feature',status='idle')
        self.change(t,body='fixed\n');self.report_as(t,'ready_for_review');self.term(t['terminal'],status='idle');self.call('feature',cmd='review-ok')
        self.call('feature',cmd='review',env={'HC_SEND_FAIL':'1'});self.assertEqual(len([c for c in self.calls('run') if 'lexa.role=reviewer' in c]),2)
    def test_boss_note_reaches_this_and_every_later_reviewer(self):
        t=self.launch(self.add());self.change(t);self.report_as(t,'ready_for_review');self.term(t['terminal'],status='idle')
        self.call('feature','An empty description is allowed.',cmd='review-ok');self.assertTrue(any('Boss: An empty description is allowed.' in c[2] for c in self.calls('send')))
        self.call('feature',cmd='review');first=self.calls('run')[-1][-1];self.assertIn("The Boss's notes for the reviews of this branch",first);self.assertIn('- round 1: An empty description is allowed.',first)
        self.write_review(t,'CHANGES REQUESTED');self.change(t,body='fixed\n');self.report_as(t,'ready_for_review')  # one report after a fix round is enough
        self.assertEqual(self.task(t['id'])['state'],'ready_for_review');self.term(t['terminal'],status='idle')
        self.call('feature',cmd='review-ok');self.call('feature',cmd='review');second=self.calls('run')[-1][-1];self.assertIn('- round 1: An empty description is allowed.',second)
        self.write_review(t,'CHANGES REQUESTED');self.change(t,body='again\n');self.report_as(t,'ready_for_review');self.term(t['terminal'],status='idle')
        self.call('feature','Only Basic and Bearer keep their scheme.',cmd='review-ok');self.call('feature',cmd='review');third=self.calls('run')[-1][-1]
        self.assertIn('- round 1: An empty description is allowed.\n- round 3: Only Basic and Bearer keep their scheme.',third)
        # a branch reviewed without a note gets no notes section
        o=self.launch(self.add('other','b.txt'));self.change(o,file='b.txt');self.report_as(o,'ready_for_review');self.term(o['terminal'],status='idle')
        self.call('other',cmd='review-ok');self.call('other',cmd='review');self.assertNotIn("The Boss's notes",self.calls('run')[-1][-1])
    def test_review_ok_and_send_can_wait_for_the_turn_themselves(self):
        t=self.launch(self.add());self.change(t);self.report_as(t,'ready_for_review');w=t['terminal']
        self.term(w,status='idle',turn=3,after_send={'state':'idle','turn':4,'screen':'REVIEW APPROVED feature@abc\n'})
        r=self.run_cmd('review-ok','--babysit','feature');self.assertEqual(r.returncode,0,r.stderr);self.assertIn('review allowed (round 1)',r.stdout);self.assertIn('REVIEW APPROVED feature@abc',r.stdout);self.assertIn('turn 4',r.stdout)
        self.term(w,status='idle',turn=4,after_send={'state':'blocked','turn':5,'screen':'Allow this? [y/n]\n'})
        r=self.run_cmd('send','--babysit',w,'please continue');self.assertEqual(r.returncode,2);self.assertIn('sent to',r.stdout);self.assertIn('BLOCKED',r.stdout)
        self.assertIn('usage',self.run_cmd('send','--babysit',w).stderr)
    def test_the_full_name_is_the_same_program(self):
        full=str(Path(BIN).with_name('lexa-flow'));short=subprocess.run([BIN,'help'],capture_output=True,text=True)
        long=subprocess.run([full,'help'],capture_output=True,text=True);self.assertEqual(long.returncode,0);self.assertEqual(long.stdout,short.stdout);self.assertIn('lf <command> --help',long.stdout)
        r=subprocess.run([full,'status'],cwd=self.repo,env=self.env,capture_output=True,text=True);self.assertEqual(r.returncode,0,r.stderr);self.assertIn('Project: fixture',r.stdout)
        self.assertEqual(subprocess.run([full,'nope'],capture_output=True,text=True).returncode,2)
    def test_boss_keeps_lessons_and_removes_them(self):
        file=self.repo/'.lexa-flow/lessons.md'
        out=self.call(cmd='lessons').stdout;self.assertIn('No lessons for fixture yet',out);self.assertIn('lf lessons add',out);self.assertFalse(file.exists())
        self.assertIn('Lessons: none yet',self.call(cmd='status').stdout)
        t=self.launch(self.add())
        r=self.call('add','--task',t['id'],'Retries with backoff live in net/retry.py;\n  use it.',cmd='lessons');self.assertIn('lesson 1 kept in '+str(file),r.stdout)
        self.assertRegex(file.read_text(),r'\n- Retries with backoff live in net/retry\.py; use it\. \(\d{4}-\d\d-\d\d, '+t['id']+r' feature\)\n$');self.assertTrue(file.read_text().startswith('# Lessons of fixture'))
        self.call('add','--task','feature','Mocking','the','clock','globally','breaks','the','scheduler','tests.',cmd='lessons')   # a branch names the task too; unquoted words are one lesson
        self.assertIn('already kept as lesson 1',self.call('add','retries with  backoff live in net/retry.py; USE it.',cmd='lessons').stdout);self.assertEqual(file.read_text().count('\n- '),2)
        out=self.call('list',cmd='lessons').stdout;self.assertIn('Lessons of fixture ('+str(file)+'): 2',out);self.assertIn('1. Retries with backoff',out);self.assertIn('2. Mocking the clock globally breaks the scheduler tests. (',out)
        self.assertIn('Lessons: 2 in '+str(file),self.call(cmd='status').stdout)
        # every refusal: no text, too long, an unknown task, an unknown option, a number that is not a lesson, an unknown subcommand
        for bad in [('add',),('add','   '),('add','x'*401),('add','--task','T9999','A lesson.'),('add','--task'),('add','--oops','A lesson.'),('rm',),('rm','0'),('rm','3'),('rm','one'),('forget','1')]:
            r=self.call(*bad,cmd='lessons',ok=False);self.assertEqual(r.returncode,1,bad);self.assertTrue(r.stderr.startswith('lf: '),bad)
        self.assertIn('at most 400 characters',self.call('add','x'*401,cmd='lessons',ok=False).stderr);self.assertIn('unknown task',self.call('add','--task','T9999','A lesson.',cmd='lessons',ok=False).stderr)
        self.assertEqual(file.read_text().count('\n- '),2)   # a refused lesson is not written
        # the file is the user's too: a line added by hand is a lesson, other lines are kept and ignored
        file.write_text(file.read_text()+'\nA remark that is not a lesson.\n- Added by hand.\n')
        self.assertIn('3. Added by hand.',self.call(cmd='lessons').stdout)
        self.assertIn('removed lesson 2: Mocking the clock',self.call('rm','2',cmd='lessons').stdout)
        text=file.read_text();self.assertNotIn('Mocking',text);self.assertIn('A remark that is not a lesson.',text);self.assertIn('- Added by hand.',text);self.assertIn('2. Added by hand.',self.call(cmd='lessons').stdout)
    def test_lessons_reach_the_worker_and_its_reviewer(self):
        plain=self.launch(self.add('plain','c.txt'));self.assertNotIn('Lessons from earlier work',self.calls('run')[-1][-1])   # no lessons, no section
        self.call('add','Retries with backoff live in net/retry.py; use it.',cmd='lessons')
        t=self.launch(self.add());prompt=self.calls('run')[-1][-1]
        self.assertIn('## Lessons from earlier work on this project',prompt);self.assertIn('do not solve a solved problem again',prompt);self.assertIn('- Retries with backoff live in net/retry.py; use it. (',prompt)
        self.assertNotIn('# Lessons of fixture',prompt)   # only the lessons, not the file's own title
        self.change(t);self.report_as(t,'ready_for_review');self.term(t['terminal'],status='idle');self.call('feature',cmd='review-ok');self.call('feature',cmd='review')
        review=self.calls('run')[-1][-1];self.assertIn('the worker had this list',review);self.assertIn('- Retries with backoff live in net/retry.py; use it. (',review)
        self.assertNotIn('Lessons from earlier work',subprocess.run([BIN,'roles','merger.md'],cwd=self.repo,env=self.env,text=True,capture_output=True).stdout)
    def test_oversized_lessons_are_reported_but_still_used(self):
        conf=self.conf;base=conf.read_text();conf.write_text(base+'MAX_LESSONS_KB=1\n')
        file=self.repo/'.lexa-flow/lessons.md';file.write_text(''.join('- Lesson number %d about a part of the project that is long enough to count.\n'%i for i in range(20)))
        for cmd in ['status','lessons']:
            out=self.call(cmd=cmd).stdout;self.assertIn('over MAX_LESSONS_KB=1',out);self.assertIn('lf lessons rm <number>',out)
        r=self.call('start',self.add());self.assertIn('over MAX_LESSONS_KB=1',r.stderr);self.assertIn('- Lesson number 19 about',self.calls('run')[-1][-1])   # reported, never refused
        conf.write_text(base+'MAX_LESSONS_KB=0\n');self.assertNotIn('MAX_LESSONS_KB',self.call(cmd='status').stdout)
        other=self.root/'kept-elsewhere.md';other.write_text('- Kept elsewhere.\n');conf.write_text(base+'LESSONS_FILE='+str(other)+'\n');self.assertIn('1. Kept elsewhere.',self.call(cmd='lessons').stdout)
    def test_cleanup_reminds_of_lessons_after_several_review_rounds(self):
        wt=self.feature();t=self.launch(self.slice('sber-client'));self.change(t);self.land(t,wt)
        state=self.local/'state.json';data=json.loads(state.read_text());data['sber-client']['rounds']='3';state.write_text(json.dumps(data))
        out=self.call('sber-client','w-sber-client',cmd='cleanup-worker').stdout;self.assertIn('lessons: sber-client took 3 review rounds',out);self.assertIn('lf lessons add',out)
        o=self.launch(self.slice('sber-orders','b.txt'));self.change(o,file='b.txt');self.land(o,wt)
        self.assertNotIn('lessons:',self.call('sber-orders','w-sber-orders',cmd='cleanup-worker').stdout)   # one round: nothing to remind of
        self.git('-c','commit.gpgsign=false','merge','--no-ff','-m','feature','sber')
        out=self.call('cleanup','sber',cmd='feature').stdout;self.assertIn('lessons: the feature sber is done',out);self.assertIn('(0 kept so far)',out)
    def test_a_newer_command_replaces_an_older_babysit(self):
        t=self.launch(self.add());self.change(t);self.report_as(t,'ready_for_review');w=t['terminal'];fast={**self.env,'LEXA_FLOW_TEST_FAST':'1'}
        def waiting():   # a babysit that keeps waiting: the agent's own background command still runs
            self.term(w,status='idle',screen='waiting\n  1 shell still running\n');p=subprocess.Popen([BIN,'babysit',w],cwd=self.repo,env=fast,text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
            time.sleep(1);self.assertIsNone(p.poll());return p
        def replaced(p):
            out,_=p.communicate(timeout=30);self.assertEqual(p.returncode,4);self.assertIn('replaced',out);self.assertNotIn('shell still running',out);self.assertEqual(len(out.strip().splitlines()),1,out)
        old=waiting();self.call(w,'please look at the report',cmd='send');replaced(old)             # send
        old=waiting();self.call('feature',cmd='review-ok');replaced(old)                            # review-ok
        old=waiting();new=subprocess.Popen([BIN,'babysit',w],cwd=self.repo,env=fast,text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE);replaced(old)   # a second babysit
        self.assertIsNone(new.poll());self.term(w,turn=9,screen='REVIEW APPROVED feature@abc\n');out,_=new.communicate(timeout=30)
        self.assertEqual(new.returncode,0);self.assertIn('REVIEW APPROVED feature@abc',out);self.assertNotIn('replaced',out)   # the newest one reports as usual
        r=subprocess.run([BIN,'babysit','--help'],cwd=self.root,env=self.env,text=True,capture_output=True);self.assertIn('One babysit per agent',r.stdout)
    def test_project_files_live_in_the_repository(self):
        del self.env['FB_TASK_HOME'];t=self.launch(self.add());home=self.repo/'.lexa-flow'
        for f in ['config.env','local/state.json','local/tasks/tasks.json','local/reviews','local/.gitignore']:self.assertTrue((home/f).exists(),f)
        for old in ['.cache/lexa-flow','.local/share/lexa-flow','.config/lexa-flow/fixture.env']:self.assertFalse((self.home/old).exists(),old)   # nothing of the project is kept in the home folder
        self.assertEqual(self.task(t['id'])['brief'].startswith(str(home/'local/tasks')),True)
        # local/ ignores itself: git sees the shared files only
        seen=self.git('status','--porcelain','--untracked-files=all');self.assertIn('.lexa-flow/config.env',seen);self.assertNotIn('local',seen)
        self.assertIn('Project files: not committed: .lexa-flow/',self.call(cmd='status').stdout)
        self.git('add','.lexa-flow');self.git('-c','commit.gpgsign=false','commit','-qm','lexa-flow config');self.assertNotIn('Project files:',self.call(cmd='status').stdout)
        self.assertEqual(self.git('ls-files','.lexa-flow'),'.lexa-flow/config.env')
        self.call('add','Retries live in net/retry.py.',cmd='lessons');self.call('copy','web',cmd='hints')
        out=self.call(cmd='status').stdout;self.assertIn('Project files: not committed:',out);self.assertIn('.lexa-flow/lessons.md',out);self.assertIn('.lexa-flow/hints/',out)
        notes=home/'notes.md';notes.write_text('Never touch the billing tables.\n');self.assertIn('Notes: '+str(notes),self.call(cmd='status').stdout)
        # the files are read from the main checkout, also when lf runs in a worker's worktree: a branch cannot change the team's rules
        wt=Path(t['worktree']);(wt/'.lexa-flow').mkdir(exist_ok=True);(wt/'.lexa-flow/config.env').write_text('PROJECT_KIND=(no-such-kind)\n(broken\n')
        env={k:v for k,v in self.env.items() if k!='FB_REPO'};r=subprocess.run([BIN,'status'],cwd=wt,env=env,text=True,capture_output=True)
        self.assertEqual(r.returncode,0,r.stderr);self.assertIn('config: '+str(home/'config.env'),r.stdout);self.assertIn('Lessons: 1 in '+str(home/'lessons.md'),r.stdout)
    def test_the_config_runs_only_when_approved(self):
        ran=self.root/'ran';base=self.conf.read_text();status=lambda:subprocess.run([BIN,'status'],cwd=self.repo,env=self.env,text=True,capture_output=True)
        trust=lambda *a:subprocess.run([BIN,'trust',*a],cwd=self.repo,env=self.env,text=True,capture_output=True)
        self.assertIn('nothing to approve',trust('--show').stdout);self.assertIn('already approved',trust().stdout)
        # a change that nobody approved (a pull, a merge, an edit): every command refuses and nothing of the file runs
        self.conf.write_text(base+'BASE=develop\ntouch "$FIXTURE/ran"\n',trust=False)
        for cmd in [['status'],['task','list'],['lessons'],['hints'],['team-up'],['verdict','x']]:
            r=subprocess.run([BIN,*cmd],cwd=self.repo,env=self.env,text=True,capture_output=True)
            self.assertEqual(r.returncode,1,cmd);self.assertIn('is not trusted on this machine',r.stderr);self.assertIn('lf trust --show',r.stderr);self.assertIn(str(self.conf.path),r.stderr)
        self.assertFalse(ran.exists(),'an unapproved config must not be executed')
        for cmd in [['help'],['playbook'],['status','--help'],['roles']]:   # what needs no config still works
            self.assertEqual(subprocess.run([BIN,*cmd],cwd=self.repo,env=self.env,text=True,capture_output=True).returncode,0,cmd)
        show=trust('--show').stdout;self.assertIn('changed since it was approved',show);self.assertIn('+BASE=develop',show);self.assertIn('+touch',show);self.assertNotIn('+WORKER_CMD',show)
        self.assertFalse(ran.exists());self.assertIn(': approved',trust().stdout);r=status();self.assertEqual(r.returncode,0,r.stderr);self.assertIn('base develop',r.stdout);self.assertTrue(ran.exists())
        # the approval is kept outside the repository and is for this exact text
        store=self.home/'.config/lexa-flow/trusted';self.assertEqual(len(list(store.glob('*/config.env'))),1);self.assertFalse(any('trusted' in str(f) for f in self.repo.rglob('*')))
        self.conf.write_text(base,trust=False);self.assertEqual(status().returncode,1);trust()
        # this machine's own config: read after the shared one, approved the same way
        local=self.local/'config.env';local.write_text('BASE=staging\nREVIEWER_CMD=(claude --model fixture)\n');r=status();self.assertEqual(r.returncode,1);self.assertIn(str(local),r.stderr)
        show=trust('--show').stdout;self.assertIn('was never approved',show);self.assertIn('BASE=staging',show);self.assertNotIn('WORKER_CMD',show)
        trust();out=status().stdout;self.assertIn('base staging',out);self.assertIn("+ this machine's "+str(local),out);self.assertIn('reviewer claude (claude --model fixture)',out)
        self.assertNotIn('config.env',self.git('status','--porcelain','--untracked-files=all').replace('.lexa-flow/config.env',''))   # the machine's file is ignored by git
        local.write_text('BASE=(broken\n');trust();r=status();self.assertEqual(r.returncode,1);self.assertIn('cannot read the project config '+str(local),r.stderr)
        # a file that is gone needs no approval; a project without a config works with the defaults
        local.unlink();self.conf.path.unlink();r=status();self.assertEqual(r.returncode,0,r.stderr);self.assertIn('config: none',r.stdout);self.assertIn('lf playbook config',r.stdout)
        self.assertIn('no config in',trust().stdout);r=trust('--bogus');self.assertEqual(r.returncode,1);self.assertIn('usage: lf trust',r.stderr)
    def test_task_add_quiet_and_start_answer_for_what_they_did(self):
        r=self.call('add','--branch','one','--name','w-one','--brief',self.brief,'--owns','a.txt','--quiet');self.assertEqual(r.stdout,'T0001\n')   # the ID alone, for --depends-on
        two=self.call('add','--branch','two','--name','w-two','--brief',self.brief,'--owns','a.txt','--depends-on','T0001','--quiet').stdout.strip();self.assertEqual(two,'T0002')
        r=self.call('list','--quiet',ok=False);self.assertIn('--quiet is for `lf task add` only',r.stderr)
        three=self.add('three','b.txt')
        self.assertEqual([x['id'] for x in self.cli('start','T0001')],['T0001'])
        out=self.cli('start',two);self.assertEqual([x['id'] for x in out],[two]);self.assertIn('queued',out[0])   # it waits for T0001, and says why
        out=self.cli('start',three);self.assertEqual([x['id'] for x in out],[three]);self.assertNotIn('queued',out[0])   # not a word about T0002, which only stays queued
        self.assertEqual([x['id'] for x in self.cli('schedule')],[two])   # schedule is where every queued task is listed
    def test_status_lists_open_work_in_lines_and_counts_the_rest(self):
        wt=self.feature();t=self.launch(self.slice('sber-client'));self.change(t);self.land(t,wt);o=self.launch(self.slice('sber-orders','b.txt'));later=self.slice('sber-wire','c.txt',deps=[o['id']])
        out=self.call(cmd='status').stdout
        self.assertIn('== Tasks: 2 open, 1 merged (JSON: lf task list',out);self.assertRegex(out,r'\n  '+o['id']+r'  sber-orders  working  into sber  worker w-sber-orders \('+o['terminal']+r'\)')
        self.assertRegex(out,r'\n  '+later+r'  sber-wire  todo  into sber  after '+o['id']);self.assertNotIn('sber-client  merged',out)   # finished tasks are counted, not listed
        self.assertIn('== Features: 1 open (JSON: lf feature list)',out);self.assertRegex(out,r'\n  sber  into main  1/3 slices merged  NOT READY')
        self.assertNotIn('"depends_on"',out);self.assertNotIn('"history"',out)   # the JSON stays in task list / feature list
        self.assertEqual(len(self.cli('list')),3)
        empty=self.root/'empty';empty.mkdir();subprocess.run(['git','init','-q','-b','main'],cwd=empty,env=self.env,check=True)
        r=subprocess.run([BIN,'status'],cwd=empty,env={**self.env,'FB_REPO':str(empty),'FB_PROJ':'empty','FB_TASK_HOME':str(self.root/'none')},text=True,capture_output=True)
        self.assertIn('== Tasks: 0 open (JSON',r.stdout);self.assertIn('== Features: 0 open (JSON',r.stdout)
    def test_cleanup_worker_takes_the_recorded_terminal(self):
        t=self.launch(self.add());self.change(t);self.approve(t);self.git('-c','commit.gpgsign=false','merge','--no-ff','-m','merge',t['branch']);self.cli('accept',t['id'])
        r=self.call('feature','w-other',cmd='cleanup-worker',ok=False);self.assertIn('recorded worker is w-feature, not w-other',r.stderr);self.assertTrue(Path(t['worktree']).exists())
        self.assertIn('cleaned up feature (w-feature)',self.call('feature',cmd='cleanup-worker').stdout);self.assertFalse(Path(t['worktree']).exists())   # no name needed: the registry knows it
        r=self.call('no-such-branch',cmd='cleanup-worker',ok=False);self.assertEqual(r.returncode,1);self.assertIn('no worker is recorded for no-such-branch',r.stderr)
        self.assertIn('usage',self.call(cmd='cleanup-worker',ok=False).stderr)
    def test_verdict_exit_codes_are_the_contract(self):
        t=self.launch(self.add());self.change(t)
        r=self.run_cmd('verdict','feature');self.assertEqual(r.returncode,5,r.stdout+r.stderr);self.assertIn('NONE',r.stdout)
        self.write_review(t,'CHANGES REQUESTED');r=self.run_cmd('verdict','feature');self.assertEqual(r.returncode,4);self.assertIn('CHANGES',r.stdout)
        self.write_review(t,'APPROVED');r=self.run_cmd('verdict','feature');self.assertEqual(r.returncode,0);self.assertIn('APPROVED',r.stdout)
        # the base changes the same file after the approval: the approval no longer covers what would be merged
        (self.repo/'a.txt').write_text('main moved\n');self.git('-c','commit.gpgsign=false','commit','-qam','main moved')
        r=self.run_cmd('verdict','feature');self.assertEqual(r.returncode,3,r.stdout);self.assertIn('STALE',r.stdout);self.assertIn('a.txt',r.stdout)
        self.assertNotEqual(self.run_cmd('merge','feature').returncode,0)
        r=self.run_cmd('verdict','no-such-branch');self.assertEqual(r.returncode,1);self.assertIn('no branch',r.stderr)
    def test_unknown_command_exits_2_and_help_lists_commands(self):
        r=subprocess.run([BIN,'no-such-command'],cwd=self.repo,env=self.env,text=True,capture_output=True)
        self.assertEqual(r.returncode,2);self.assertIn('unknown command',r.stderr);self.assertIn('lf help',r.stderr)
        for a in (['help'],['--help'],[]):
            out=subprocess.run([BIN,*a],cwd=self.repo,env=self.env,text=True,capture_output=True).stdout
            for c in ['team-up','babysit','review-ok','feature','playbook','install-skill']:self.assertIn(c,out)
    def test_babysit_exit_codes_0_turn_ended_2_blocked_1_gone(self):
        t=self.launch(self.add());w=t['terminal']
        self.term(w,status='idle',screen='line one\n\nREADY FOR REVIEW feature@abc\n')
        r=self.run_cmd('babysit',w);self.assertEqual(r.returncode,0,r.stderr);self.assertIn('READY FOR REVIEW feature@abc',r.stdout);self.assertIn('idle',r.stdout)
        self.term(w,status='blocked',screen='Allow this command? [y/n]\n')
        r=self.run_cmd('babysit',w);self.assertEqual(r.returncode,2);self.assertIn('BLOCKED',r.stdout);self.assertIn('Allow this command?',r.stdout)
        self.term(w,state='finished');r=self.run_cmd('babysit',w);self.assertEqual(r.returncode,1);self.assertIn('not live',r.stdout)
        self.assertNotEqual(self.run_cmd('babysit').returncode,0)
    def test_babysit_resumes_a_dropped_connection_and_gives_up_after_too_many(self):
        t=self.launch(self.add());w=t['terminal']
        self.term(w,status='error',screen='API Error: connection reset\n',after_send={'state':'idle','turn':2,'screen':'all done\n'})
        r=self.run_cmd('babysit',w);self.assertEqual(r.returncode,0,r.stdout+r.stderr);self.assertIn('1 resumes',r.stdout);self.assertIn('all done',r.stdout)
        self.assertTrue(any('dropped API connection' in c[2] for c in self.calls('send')))
        # an API error on screen counts even when hc says idle; it never recovers here
        self.term(w,status='idle',screen='working…\nAPI Error: overloaded\n')
        r=self.run_cmd('babysit',w);self.assertEqual(r.returncode,1);self.assertIn('too many API retries',r.stdout)
    def test_babysit_waits_out_usage_limits_and_background_shells(self):
        t=self.launch(self.add());w=t['terminal']
        self.term(w,status='idle',screen='Usage limit reached, resets 3pm\n')
        r=self.run_cmd('babysit',w);self.assertEqual(r.returncode,1);self.assertIn('usage limit',r.stdout)
        # a turn that ended while the agent's own background command runs is not the end
        self.term(w,status='idle',turn=4,screen='waiting for my reviewer\n  1 shell still running\n')
        p=subprocess.Popen([BIN,'babysit',w],cwd=self.repo,env={**self.env,'LEXA_FLOW_TEST_FAST':'1'},text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        time.sleep(1);self.assertIsNone(p.poll(),'babysit must keep waiting while a background shell runs')
        self.term(w,turn=5,screen='REVIEW APPROVED feature@abc\n');out,_=p.communicate(timeout=30)
        self.assertEqual(p.returncode,0);self.assertIn('REVIEW APPROVED',out)
    def test_send_refuses_a_busy_or_dead_agent_and_babysit_waits_for_the_reply(self):
        t=self.launch(self.add());w=t['terminal']
        r=self.run_cmd('send',w,'hello');self.assertNotEqual(r.returncode,0);self.assertIn('is working right now',r.stderr);self.assertFalse(self.calls('send'))
        self.assertIn('usage',self.run_cmd('send',w).stderr)
        self.term(w,status='idle',turn=7,screen='old turn\n',after_send={'state':'idle','turn':8,'screen':'the reply\n'})
        r=self.run_cmd('send',w,'hello');self.assertEqual(r.returncode,0,r.stderr);self.assertIn('sent to',r.stdout)
        r=self.run_cmd('babysit',w);self.assertEqual(r.returncode,0);self.assertIn('the reply',r.stdout);self.assertIn('turn 8',r.stdout)
        self.term(w,state='finished');r=self.run_cmd('send',w,'hello');self.assertIn('is not live',r.stderr)
    def test_wait_review_exit_codes_0_verdict_2_blocked_1_no_verdict(self):
        t,rv=self.reviewing()
        r=self.run_cmd('wait-review','other');self.assertNotEqual(r.returncode,0);self.assertIn('no review of other in progress',r.stderr)
        self.term(rv,status='blocked',screen='Trust this folder?\n')
        r=self.run_cmd('wait-review','feature');self.assertEqual(r.returncode,2);self.assertIn('BLOCKED',r.stdout);self.assertIn('Trust this folder?',r.stdout)
        self.term(rv,status='idle',screen='I could not finish\n')
        r=self.run_cmd('wait-review','feature');self.assertEqual(r.returncode,1);self.assertIn('without a verdict',r.stdout);self.assertIn('I could not finish',r.stdout)
        self.term(rv,state='finished');r=self.run_cmd('wait-review','feature');self.assertEqual(r.returncode,1);self.assertIn('is gone',r.stdout)
        # a verdict for an older commit is not a verdict for this review
        (self.local/'reviews/review-feature.md').write_text('feature@0000000: APPROVED — old\n')
        self.assertEqual(self.run_cmd('wait-review','feature').returncode,1)
        self.write_review(t,'CHANGES REQUESTED');r=self.run_cmd('wait-review','feature')
        self.assertEqual(r.returncode,0,r.stdout+r.stderr);self.assertIn('CHANGES',r.stdout);self.assertIn('review-feature.md',r.stdout)
    def test_watchdog_reports_worker_problems(self):
        once=lambda:self.run_cmd('watch','--once').stdout
        self.assertIn('all fine',once())
        t=self.launch(self.add());w=t['terminal']
        self.term(w,status='blocked');self.assertIn('is BLOCKED',once())
        self.term(w,status='error');self.assertIn('is in error',once())
        self.term(w,status='idle',idle_min=3);self.assertIn('all fine',once())
        self.term(w,status='idle',idle_min=12,screen='QUESTION: which port?\n');out=once();self.assertRegex(out,r'idle for 1[12] min');self.assertIn('QUESTION: which port?',out)
        self.term(w,status='idle',idle_min=12,screen='waiting\n 1 shell still running\n');self.assertIn('all fine',once())  # its own background command
        self.term(w,status='working',screen='same screen\n');outs=[once() for _ in range(4)]
        self.assertIn('all fine',outs[0]);self.assertIn('has not changed',outs[3])
        self.term(w,screen='it moved\n');self.assertIn('all fine',once())
        self.term(w,state='finished');self.assertIn('is gone',once())
    def test_watchdog_reports_review_merge_and_team_problems(self):
        once=lambda:self.run_cmd('watch','--once').stdout
        t,rv=self.reviewing();w=t['terminal'];self.term(w,status='working',screen='waiting for review\n')
        self.term(rv,status='blocked');self.assertIn('reviewer '+rv+' is BLOCKED',once())
        self.term(rv,status='idle',idle_min=6);self.assertRegex(once(),r'stopped [56] min ago without a verdict')
        self.term(rv,state='finished');self.assertIn('is gone without a verdict',once())
        self.write_review(t,'APPROVED');self.term(w,status='idle',idle_min=6);out=once();self.assertIn('has not picked it up',out);self.assertIn('APPROVED',out)
        self.report_as(t,'approved');self.call(cmd='team-up');self.term('fixture-merger',status='idle');self.call('feature',cmd='merge')
        self.term('fixture-merger',status='idle',idle_min=6,screen='NOT MERGED — checks failed after merge: tests\n')
        out=once();self.assertIn('merge not done',out);self.assertIn('NOT MERGED — checks failed',out)
        self.term('fixture-merger',status='blocked');self.assertIn('merger fixture-merger is BLOCKED',once())
        self.term('fixture-merger',state='finished');self.assertIn('merger fixture-merger is gone',once())
        conf=self.conf;conf.write_text(conf.read_text()+'DEV_CMD=(fixture-dev)\n');self.assertIn('dev server fixture-dev is down',once())
    def test_watchdog_exits_only_for_a_problem_it_has_not_reported(self):
        t=self.launch(self.add());self.term(t['terminal'],status='blocked')
        r=self.run_cmd('watch','1');self.assertEqual(r.returncode,0);self.assertIn('* feature: worker',r.stdout);self.assertIn('start `lf watch` again',r.stdout)
        p=subprocess.Popen([BIN,'watch','1'],cwd=self.repo,env={**self.env,'LEXA_FLOW_TEST_FAST':'1'},text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        time.sleep(1.5);self.assertIsNone(p.poll(),'a problem already reported must not end the watchdog again')
        self.term('boss',screen='');self.call(cmd='team-up');self.term('fixture-merger',state='finished')  # a new problem appears
        out,_=p.communicate(timeout=30);self.assertIn('* merger fixture-merger is gone',out);self.assertIn('  feature: worker',out);time.sleep(0.5)
    def test_restart_dev_puts_the_new_server_in_the_old_place(self):
        r=self.run_cmd('restart-dev');self.assertNotEqual(r.returncode,0);self.assertIn('DEV_CMD is not set',r.stderr)
        conf=self.conf;conf.write_text(conf.read_text()+'DEV_CMD=(fixture-dev --port 1)\n')
        self.call(cmd='team-up');old=self.term('fixture-dev');self.assertIn(old,self.panes(self.layout()))
        r=self.run_cmd('restart-dev');self.assertEqual(r.returncode,0,r.stderr);new=self.term('fixture-dev')
        self.assertNotEqual(old,new);self.assertIn(old+' -> '+new,r.stdout);panes=self.panes(self.layout());self.assertIn(new,panes);self.assertNotIn(old,panes)
        self.assertEqual(self.db()[new]['labels'].get('herdr.tab'),self.layout()['spaces'][0]['tabs'][1]['id'])
    def test_review_gates_refuse_uncommitted_work(self):
        t=self.launch(self.add());self.change(t);self.report_as(t,'ready_for_review');self.term(t['terminal'],status='idle')
        (Path(t['worktree'])/'a.txt').write_text('not committed\n')
        r=self.run_cmd('review-ok','feature');self.assertNotEqual(r.returncode,0);self.assertIn('uncommitted changes',r.stderr)
        self.git('checkout','a.txt',where=t['worktree']);self.call('feature',cmd='review-ok')
        (Path(t['worktree'])/'a.txt').write_text('not committed\n')
        r=self.run_cmd('review','feature');self.assertNotEqual(r.returncode,0);self.assertIn('uncommitted changes',r.stderr);self.assertEqual(len(self.calls('run')),1)
        self.assertIn('no branch',self.run_cmd('review-ok','nope').stderr);self.assertIn('no branch',self.run_cmd('review','nope').stderr)
    def test_merge_needs_a_live_idle_merger(self):
        t=self.launch(self.add());self.change(t);self.approve(t)
        r=self.run_cmd('merge','feature');self.assertNotEqual(r.returncode,0);self.assertIn('is not live',r.stderr);self.assertIn('team-up',r.stderr)
        self.call(cmd='team-up');r=self.run_cmd('merge','feature');self.assertNotEqual(r.returncode,0);self.assertIn('is busy',r.stderr)
        self.assertEqual(self.task(t['id'])['state'],'approved');self.assertFalse(self.calls('send') and any('Command: merge' in c[2] for c in self.calls('send')))
        self.term('fixture-merger',state='finished');r=self.run_cmd('merge','--wait','feature');self.assertNotEqual(r.returncode,0)
    def test_cleanup_refuses_the_wrong_terminal_dirty_work_and_env_values_never_leak(self):
        (self.repo/'.gitignore').write_text('.env\n');self.git('add','.gitignore');self.git('-c','commit.gpgsign=false','commit','-qm','ignore env')
        (self.repo/'.env').write_text('TOKEN=main-secret\n')
        conf=self.conf;conf.write_text(conf.read_text()+'COPY=(.env)\n')
        t=self.launch(self.add());wt=Path(t['worktree']);self.assertEqual((wt/'.env').read_text(),'TOKEN=main-secret\n')
        self.change(t);self.approve(t)
        r=self.run_cmd('cleanup-worker','feature','w-other');self.assertIn('refusing to kill the wrong terminal',r.stderr)
        r=self.run_cmd('cleanup-worker','feature','w-feature');self.assertIn('is not merged into main',r.stderr)
        self.git('-c','commit.gpgsign=false','merge','--no-ff','-m','merge','feature');self.cli('accept',t['id'])
        (wt/'a.txt').write_text('late edit\n');r=self.run_cmd('cleanup-worker','feature','w-feature');self.assertIn('uncommitted changes',r.stderr)
        self.git('checkout','a.txt',where=wt);(wt/'.env').write_text('TOKEN=main-secret\nNEW_KEY=worker-secret-value\n')
        r=self.run_cmd('cleanup-worker','feature','w-feature');self.assertNotEqual(r.returncode,0);self.assertIn('NEW_KEY',r.stderr)
        self.assertNotIn('worker-secret-value',r.stdout+r.stderr);self.assertNotIn('main-secret',r.stdout+r.stderr);self.assertTrue(wt.is_dir());self.assertFalse(self.calls('kill'))
        (self.repo/'.env').write_text('TOKEN=main-secret\nNEW_KEY=moved\n')
        r=self.run_cmd('cleanup-worker','feature','w-feature');self.assertEqual(r.returncode,0,r.stderr);self.assertFalse(wt.exists());self.assertNotIn('feature',self.git('branch','--list','feature'))
    def test_feature_refusals(self):
        for name,why in [('main','is the base branch'),('bad..name','bad branch name')]:
            r=self.run_cmd('feature','add',name);self.assertNotEqual(r.returncode,0);self.assertIn(why,r.stderr)
        self.git('branch','taken');self.assertIn('already exists',self.run_cmd('feature','add','taken').stderr)
        self.launch(self.add('busy'));self.assertIn('already',self.run_cmd('feature','add','busy').stderr)
        self.assertIn('usage',self.run_cmd('feature','nonsense').stderr)
        self.feature();self.assertIn('is not an open feature',self.run_cmd('feature','cleanup','nope').stderr)
        r=self.run_cmd('feature','check','sber');self.assertNotEqual(r.returncode,0);self.assertIn('no slice has been merged',r.stdout+r.stderr)
        r=self.run_cmd('feature','check','nope');self.assertNotEqual(r.returncode,0);self.assertIn('is not an open feature',r.stdout+r.stderr)
    def test_task_report_and_final_state_refusals(self):
        t=self.launch(self.add());self.change(t)
        r=self.call('report',t['id'],'--state','bogus','--file',self.report,env={'HC_TERMINAL_ID':t['terminal']},ok=False);self.assertIn('--state must be one of',r.stderr)
        r=self.call('report',t['id'],'--state','approved','--file',self.report,env={'HC_TERMINAL_ID':t['terminal']},ok=False)
        self.assertEqual(self.task(t['id'])['state'],'working')
        self.approve(t);self.git('-c','commit.gpgsign=false','merge','--no-ff','-m','merge','feature');self.cli('accept',t['id'])
        self.assertIn('final',self.call('cancel',t['id'],ok=False).stderr);self.assertIn('final',self.call('scope',t['id'],'--owns','b.txt',ok=False).stderr)
        self.assertIn('unknown option',self.call('add','--branch','x','--bogus','y',ok=False).stderr)
    def test_role_overrides_are_used_and_unknown_variables_fail_loudly(self):
        roles=self.root/'roles';roles.mkdir();(roles/'worker.md').write_text('CUSTOM RULES for {{BRANCH}} on {{PROJ}}')
        self.env['LEXA_FLOW_ROLES']=str(roles);self.launch(self.add());self.assertIn('CUSTOM RULES for feature on fixture',self.calls('run')[0][-1])
        (roles/'worker.md').write_text('rules with {{NO_SUCH_VAR}}')
        r=self.call('start',self.add('second','b.txt'),ok=False);self.assertIn('unknown template variables: NO_SUCH_VAR',r.stdout+r.stderr);self.assertEqual(len(self.calls('run')),1)
        self.assertIn('no role template',subprocess.run([BIN,'roles','nope'],env=self.env,text=True,capture_output=True).stderr)
    def test_config_refusals(self):
        conf=self.conf;base=conf.read_text()
        conf.write_text(base+'PROXY_PASSWORD=(hunter2-secret\nBASE=develop\n');r=self.run_cmd('status');self.assertNotEqual(r.returncode,0)
        self.assertIn('cannot read the project config',r.stderr);self.assertIn('line',r.stderr);self.assertIn('bash -n',r.stderr);self.assertNotIn('hunter2-secret',r.stdout+r.stderr)
        conf.write_text(base);r=self.run_cmd('status',env={'MAX_PARALLEL_WORKERS':'0'});self.assertIn('MAX_PARALLEL_WORKERS must be positive',r.stderr)
        env={k:v for k,v in self.env.items() if k!='FB_REPO'};r=subprocess.run([BIN,'status'],cwd=self.root,env=env,text=True,capture_output=True)
        self.assertNotEqual(r.returncode,0);self.assertIn("project's git repository",r.stderr)
    def test_layout_commands_repair_the_app_layout(self):
        self.call(cmd='team-up');m=self.term('fixture-merger')
        self.assertIn(m,self.run_cmd('layout','show').stdout)
        r=self.run_cmd('layout','swap','t-missing','t-new');self.assertIn('not found in the layout',r.stdout)
        r=self.run_cmd('layout','swap',m,'t-new');self.assertIn('ok',r.stdout);self.assertIn('t-new',self.panes(self.layout()))
        self.assertIn('no such space',self.run_cmd('layout','rm-folder','/no/such/folder').stdout)
        self.assertNotEqual(self.run_cmd('layout','nonsense').returncode,0)
    def test_every_command_explains_itself(self):
        for cmd in ['task','feature','merge','review','verdict','watch','babysit','mkworker','cleanup-worker','review-ok','wait-review','send','status','team-up','team-down','hints','lessons','trust','restart-dev','layout','playbook','install-skill','roles']:
            r=subprocess.run([BIN,cmd,'--help'],cwd=self.root,env=self.env,text=True,capture_output=True)
            self.assertEqual(r.returncode,0,cmd);self.assertIn('lf '+cmd,r.stdout)
        r=subprocess.run([BIN,'nonsense'],cwd=self.repo,env=self.env,text=True,capture_output=True);self.assertEqual(r.returncode,2);self.assertIn('unknown command',r.stderr)

if __name__=='__main__':unittest.main()
