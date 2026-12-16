import os, subprocess as sp, pathlib as pl, shutil, sys, platform
root=pl.Path.cwd()
print(platform.platform(),platform.machine(),flush=True)
env=dict(os.environ,CARGO_TARGET_DIR=str(root/'bench-target'))
def run(*cmd,cwd=root,**kw):
    return sp.run(cmd,cwd=cwd,env=env,check=True,**kw)
run('rustc','-Vv')
ext='.exe' if os.name=='nt' else ''
for name,sha in [('base','be6eb77359f6b9bd02cca045bd6560952d2e3a14'),('new','4011cf11357a396dd68b6dfbc6583f1e683e5bf6')]:
    folder=root/name
    run('git','worktree','add','--detach',str(folder),sha)
    print(name,sha,flush=True)
    if name=='new':
        run('cargo','test','--locked','--release','--test','main','adaptive',cwd=folder)
    shutil.copyfile('probe.rs',folder/'examples'/'probe.rs')
    run('cargo','build','--release','--locked','--example','probe',cwd=folder)
    exe=root/(name+'-probe'+ext)
    shutil.copy2(root/'bench-target'/'release'/'examples'/('probe'+ext),exe)
    output=sp.check_output([str(exe)],text=True)
    print(output,flush=True)
    assert ('NoRetryProgress' in output)==(name=='new')
    assert ('InvalidParameter(MinimumScale)' in output)==(name=='new')
with open('times.txt','w') as f:
    for i in range(1,121):
        for name in (['base','new'] if i%2 else ['new','base']):
            data=sp.check_output([str(root/(name+'-probe'+ext)),'bench'],text=True).splitlines()
            assert len(data)==4
            for row in data:
                print(i,name,row,file=f)
run(sys.executable,'stats.py')
print(open('times.txt').read())
