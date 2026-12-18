"""Summarize a private Chrome trace. No URLs, source text, event arguments or user data."""
from collections import Counter, defaultdict
import json
import re
from pathlib import Path
import sys

root=Path(sys.argv[1])
events=json.loads((root/'trace.json').read_bytes())['traceEvents']
names={e['tid']:e['args']['name'] for e in events if e['name']=='thread_name'}
processes={e['pid']:e['args']['name'] for e in events if e['name']=='process_name'}
targets={e['id']:e['tid'] for e in events if e['name']=='Profile'}
nodes=defaultdict(dict)
counts=defaultdict(Counter)
for e in events:
    if e['name']!='ProfileChunk':
        continue
    data=e['args']['data']['cpuProfile']
    for n in data.get('nodes',[]):
        nodes[e['id']][n['id']]=n
    counts[e['id']].update(data.get('samples',[]))


def label(frame):
    name=re.sub(r'\[[0-9a-f]{10,}\]','',frame['functionName'])
    if frame.get('codeType')!='wasm':
        return name[:110] or '(anonymous JS)'
    if 'FunctionSystem<' in name and ' as bevy_ecs::system::system::System>' in name:
        name=name.split(' as bevy_ecs::system::system::System>')[0].split('), (), (), ')[-1]
        return 'System · '+(name.split('<')[0].rstrip('>')[:145] or '(generic)')
    name=re.sub(r'^<&mut (.*?) as core::ops::function::FnMut.*',r'\1',name)
    name=re.sub(r'\[\d+\]$','',name)
    name=re.sub(r'::<.*','',name)
    if len(name)>170:
        name=name[:92]+'…'+name[-63:]
    return name


def fold(paths):
    rows=[]
    ids={}
    for path,count in paths.items():
        parent=0
        for name in path:
            token=(parent,name)
            if token not in ids:
                rows.append([parent,name,0,0])
                ids[token]=len(rows)
            parent=ids[token]
            rows[parent-1][2]+=count
    return rows


profiles={}
for k,tree in nodes.items():
    all_names=[v['callFrame']['functionName'] for v in tree.values()]
    kind='Engine worker' if 'enter_frame_with_mouse' in all_names else 'Code model' if 'runJob' in all_names else 'Page'
    assert kind not in profiles
    names[targets[k]]=kind
    paths=Counter()
    for i,n in counts[k].items():
        path=[]
        while i in tree:
            frame=tree[i]
            name=label(frame['callFrame'])
            if name not in ['(root)','(idle)'] and (not path or name!=path[-1]):
                path.append(name)
            i=frame.get('parent')
        if path:
            paths[tuple(reversed(path))]+=n
    profiles[kind]=fold(paths)
    print(kind, len(profiles[kind]),sum(paths.values()),file=sys.stderr)
# Only outer tasks with thread CPU timestamps. Child events are nested.
tasks=Counter()
for e in events:
    if e['name']!='ThreadControllerImpl::RunTask' or not e.get('tdur'):
        continue
    key=(processes[e['pid']],names.get(e['tid'],'Other'),e['args'].get('src_func','Unlabelled task'))
    tasks[key]+=e['tdur']
profiles['Thread tasks']=fold(tasks)
print(json.dumps(profiles,separators=(',',':')))
