from pathlib import Path
import sys, shutil, uuid, json

base=Path(__file__).resolve().parents[1]/'target'/'test-fixtures'
if __name__=='__main__':
    if 'clean' in sys.argv:
        if base.is_dir() and not base.is_symlink() and (base/'.generated').exists():
            shutil.rmtree(base)
        sys.exit()
    base.mkdir(exist_ok=True)
    (base/'.generated').touch()
    mb=1024**2
    for size in (100,1024):
        row=b'2026-01-02T03:04:05Z INFO event id=12345'.ljust(127,b' ')+b'\n'
        block=row*(mb//128)
        with (base/f'{size}.log').open('wb') as f:
            for i in range(size):
                f.write(block)
            f.seek(65533)
            f.write('İ😀boundary'.encode())
    with (base/'single.json').open('wb') as f:
        f.write(b'["')
        for _ in range(49): f.write(b'x'*mb)
        f.write(b'x'*(mb-4)+b'"]')
    (base/'mixed.txt').write_bytes('İstanbul\r\nMünchen 😀\re\u0301\n'.encode())
    (base/'bad.bin').write_bytes(b'\xff\xfe\x00\xd8')
    (base/'sample.rs').write_text('fn main() { println!("Merhaba"); }\n')
    profile=base/'test-session'
    drafts=profile/'drafts'
    drafts.mkdir(exist_ok=True,parents=True)
    rows=[]
    for i in range(30):
        uid=str(uuid.UUID(int=i+1))
        p=base/f'file{i}.txt'
        p.write_text(f'Sample {i}\n')
        rows.append(dict(id=uid,title=p.name,path=str(p),dirty=i<3))
        if i<3:
            (drafts/(uid+'.json')).write_text(json.dumps(dict(text=f'Draft {i}',encoding='UTF-8',path=str(p))))
    (profile/'session-v1.json').write_text(json.dumps(dict(tabs=rows,active=rows[0]['id'])))
    print('Fixtures ready')
