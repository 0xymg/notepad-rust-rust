from pathlib import Path
import tempfile,subprocess,os,time,sys,json,statistics,signal
root=Path(__file__).resolve().parents[1]
name=(root/'PRODUCT_NAME').read_text().strip()
exe=root/os.getenv('RSPAD_EXE',f'dist/{name}.app/Contents/MacOS/{name}')
def run(test,folder,*args):
    env=dict(os.environ,RSPAD_PROFILE=str(folder),RSPAD_TEST=test,RSPAD_BENCH='1')
    start=time.monotonic_ns()
    proc=subprocess.run([exe,*args],env=env,capture_output=True,timeout=110 if test=="idle" else 25)
    elapsed=time.monotonic_ns()-start
    if proc.returncode!=(-signal.SIGKILL if test=='crash' else 0):
        print(proc.stdout.decode(),proc.stderr.decode()[-3500:])
        raise RuntimeError(proc.returncode)
    data=proc.stdout.decode()
    print(test,data,flush=True)
    return dict(request_ns=start,process_ns=elapsed,trace=data.splitlines())
def fresh():
    return Path(tempfile.mkdtemp(prefix="test-",dir=root/'target'))
if __name__=="__main__":
    if 'idle' in sys.argv:
        (root/'benchmarks/idle.json').write_text(json.dumps(run('idle',fresh()),indent=2))
    elif 'logs' in sys.argv:
        run('session',root/'target/test-fixtures/test-session')
        rows={file:[run('fixture',fresh(),root/'target/test-fixtures'/file) for i in range(5)] for file in ('100.log','1024.log','single.json','sample.rs')}
        (root/'benchmarks/files.json').write_text(json.dumps(rows,indent=2))
    elif 'bench' in sys.argv:
        rows=[run("launch",fresh()) for _ in range(30)]
        (root/'benchmarks/launch.json').write_text(json.dumps(rows,indent=2))
    else:
        folder=fresh()
        print(folder,flush=True)
        result=run("smoke",folder)
        (root/'benchmarks/smoke.json').write_text(json.dumps(result,indent=2))
        folder=fresh()
        run("crash",folder)
        run("restore",folder)
        (folder/'session-v1.json').write_text('{')
        run('damaged',folder)
        run('saving',fresh())
        run('columns',fresh())

