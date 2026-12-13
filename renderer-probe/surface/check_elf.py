"""Fail if an ARMv7 render library imports unexpected platform symbols."""
import struct
import sys
from pathlib import Path

def check(path):
    data = Path(path).read_bytes()
    if data[:6] != b'\x7fELF\x01\x01' or struct.unpack_from('<H',data,18)[0] != 40:
        raise ValueError('Expected little endian ARM32 ELF')
    offset = struct.unpack_from('<I',data,32)[0]
    size,count = struct.unpack_from('<HH',data,46)
    sections = [struct.unpack_from('<10I',data,offset+i*size) for i in range(count)]
    table = next(s for s in sections if s[1] == 11)
    names = sections[table[6]][4]
    imports = set()
    for pos in range(table[4],table[4]+table[5],table[9]):
        name,_,_,info,_,index = struct.unpack_from('<IIIBBH',data,pos)
        if name and index == 0 and info >> 4 != 2:
            imports.add(data[names+name:data.index(0,names+name)].decode())
    expected = {'ANativeWindow_'+fn for fn in ('fromSurface','getWidth','getHeight','lock','unlockAndPost','release')}
    if imports != expected:
        raise ValueError(f'Unexpected ELF imports or missing functions: {imports ^ expected}')
    print('Verified ANativeWindow imports')

if __name__ == '__main__':
    check(sys.argv[1])
