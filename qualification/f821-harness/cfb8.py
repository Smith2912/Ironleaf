import ctypes
LIB=ctypes.CDLL('/helpers/libironleaf_cfb8.so')
class State(ctypes.Structure):
 _fields_=[('key',ctypes.c_ubyte*176),('iv',ctypes.c_ubyte*16),('encrypt',ctypes.c_int)]
assert ctypes.sizeof(State)==196
LIB.cfb_init.argtypes=[ctypes.POINTER(State),ctypes.c_void_p,ctypes.c_void_p,ctypes.c_int];LIB.cfb_init.restype=ctypes.c_int
LIB.cfb_update.argtypes=[ctypes.POINTER(State),ctypes.c_void_p,ctypes.c_size_t,ctypes.c_void_p];LIB.cfb_update.restype=ctypes.c_int
LIB.cfb_known_answers.argtypes=[];LIB.cfb_known_answers.restype=ctypes.c_int
def known_answers():assert LIB.cfb_known_answers()==1
class CFB8:
 def __init__(self,key,iv,encrypt):
  assert len(key)==len(iv)==16;self.s=State();self.bytes=0;self.calls=0
  assert LIB.cfb_init(ctypes.byref(self.s),key,iv,int(encrypt))==1
 def update(self,data):
  assert len(data)<=4096 and self.bytes+len(data)<=262144
  out=ctypes.create_string_buffer(len(data));assert LIB.cfb_update(ctypes.byref(self.s),data,len(data),out)==1
  self.bytes+=len(data);self.calls+=1;return out.raw
