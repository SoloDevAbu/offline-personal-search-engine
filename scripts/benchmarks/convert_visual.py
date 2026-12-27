"""Developer only. Convert verified TinyCLIP ZIP tensors and CLIP merges with NumPy."""
import gzip
import hashlib
import struct
from pathlib import Path
import collections, pickle, io, zipfile, sys
import numpy as np
def load(path):
    z=zipfile.ZipFile(path)
    prefix=z.namelist()[0].split('/')[0]
    def rebuild(data,offset,shape,stride,*args):
        return np.ndarray(shape,dtype=data.dtype,buffer=data,offset=offset*data.itemsize,strides=tuple(i*data.itemsize for i in stride))
    class U(pickle.Unpickler):
        def find_class(self,m,n):
            return {('collections','OrderedDict'):collections.OrderedDict,('torch._utils','_rebuild_tensor_v2'):rebuild,('torch','HalfStorage'):'<f2',('torch','FloatStorage'):'<f4',('torch','LongStorage'):'<i8'}[(m,n)]
        def persistent_load(self,key):
            return np.frombuffer(z.read(prefix+'/data/'+key[2]),key[1])
    return U(io.BytesIO(z.read(prefix+'/data.pkl'))).load()['state_dict']

def verify(path, expected):
    if hashlib.sha256(Path(path).read_bytes()).hexdigest()!=expected:
        raise ValueError("Unexpected resource")

def convert(source, merges, out):
    verify(source, {
      '8.pt':'3d9f86a556cd13acc1aa6cc18495a79ffd1f58b6f17a552400bdefd244c3a92c',
      '22.pt':'fadfe0486c7eb64208d2cfe4dec08120b284a37a11dc2c63cb5dfbac0ed4f018'
    }[Path(source).name])
    verify(merges,'924691ac288e54409236115652ad4aa250f48203de50a9e4722a6ecd48d6804a')
    tensors={k.split('.',2)[2] if k.startswith('_') else k.split('.',1)[1]:v
             for k,v in load(source).items() if 'logit_scale' not in k}
    def u(n):out.write(struct.pack('<I',n))
    def f(a):out.write(np.asarray(a,dtype='<f4').tobytes())
    def q(a):
        a=a.astype('<f4')
        scale=np.maximum(np.abs(a).max(axis=1),1e-12)/127
        f(scale)
        out.write(np.rint(a/scale[:,None]).astype('i1').tobytes())
    # Store CLIP merges as pairs of prior IDs. The runtime needs no unicode byte map.
    visible=[*range(33,127),*range(161,173),*range(174,256)]
    other=[b for b in range(256) if b not in visible]
    out.write(bytes((visible+other).index(i) for i in range(256)))
    chars=list(map(chr,visible+list(range(256,256+len(other)))))
    ids={x:i for i,x in enumerate(chars+[c+'</w>' for c in chars])}
    for i,line in enumerate(gzip.open(merges,'rt',encoding='utf-8').read().splitlines()[1:48895]):
        a,b=line.split()
        out.write(struct.pack('<HH',ids[a],ids[b]))
        ids[a+b]=512+i
    assert i==48893
    header=out.tell()
    u(0)
    for prefix in ['visual.', '']:
        if not prefix:
            offset=out.tell()
            out.seek(header)
            u(offset)
            out.seek(offset)
        def t(name):return tensors.pop(prefix+name)
        def norm(name):
            f(t(name+'.weight'))
            f(t(name+'.bias'))
        pos=t('positional_embedding')
        u(pos.shape[1])
        f(pos)
        if prefix:
            f(t('class_embedding'))
            w=t('conv1.weight')
            q(w.transpose(0,2,3,1).reshape(len(w),-1))
            norm('ln_pre')
        else:
            q(t('token_embedding.weight'))
        layers=1+max(int(k.split('.')[2+bool(prefix)]) for k in tensors if k.startswith(prefix+'transformer.resblocks.'))
        u(layers)
        for i in range(layers):
            r=f'transformer.resblocks.{i}.'
            for group,a,b,ln in [('attn.','in_proj_','out_proj.','ln_1'),('mlp.','c_fc.','c_proj.','ln_2')]:
                key=r+group+a
                if prefix+key+'weight' not in tensors:
                    u(0)
                    continue
                matrix=t(key+'weight')
                u(len(matrix))
                norm(r+ln)
                q(matrix)
                f(t(key+'bias'))
                q(t(r+group+b+'weight'))
                f(t(r+group+b+'bias'))
        norm('ln_post' if prefix else 'ln_final')
        q(t('proj' if prefix else 'text_projection').T)
    assert not tensors, list(tensors)
if __name__=='__main__':
    with open(sys.argv[3],'wb') as dst:
        convert(sys.argv[1],sys.argv[2],dst)
