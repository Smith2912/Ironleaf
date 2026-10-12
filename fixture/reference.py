# Independent fixed-format reference helpers; no native crypto/package imports.
# This module is prepared for review, not executed against a native worker yet.
def tlv(tag,body):
 n=len(body)
 size=bytes([n]) if n<128 else bytes([0x80+(n.bit_length()+7)//8])+n.to_bytes((n.bit_length()+7)//8,'big')
 return bytes([tag])+size+body

def parse_public_der(data,bits):
 assert len(data)==(162 if bits==1024 else 294)
 def take(data,start,tag):
  assert start+2<=len(data) and data[start]==tag
  i=start+1;n=data[i];i+=1
  if n&128:
   width=n&127;assert 1<=width<=2 and i+width<=len(data)
   raw=data[i:i+width];assert raw[0]!=0;n=int.from_bytes(raw,'big');i+=width;assert n>=128
  end=i+n;assert end<=len(data)
  return data[i:end],end
 sequence,end=take(data,0,0x30);assert end==len(data)
 algorithm,pos=take(sequence,0,0x30)
 assert algorithm==bytes.fromhex('06092a864886f70d0101010500')
 key,pos=take(sequence,pos,0x03);assert pos==len(sequence) and key[0]==0
 rsa,end=take(key,1,0x30);assert end==len(key)
 modulus,pos=take(rsa,0,2);exponent,pos=take(rsa,pos,2);assert pos==len(rsa)
 assert modulus[0]==0 and modulus[1]&128 and len(modulus)==bits//8+1
 assert exponent==b'\x01\x00\x01'
 number=int.from_bytes(modulus,'big');assert number.bit_length()==bits
 rebuilt=tlv(0x30,tlv(0x30,algorithm)+tlv(3,b'\0'+tlv(0x30,tlv(2,modulus)+tlv(2,exponent))))
 assert rebuilt==data
 return number,65537

def synthetic_encrypt(plain,modulus,exponent,width):
 assert len(plain) in (4,16)
 # Deterministic nonzero padding is solely an offline test vector, not encryption
 # advice or production randomness. This invokes public integer arithmetic only.
 encoded=b'\0\x02'+b'\x42'*(width-len(plain)-3)+b'\0'+plain
 assert len(encoded)==width and len(plain)+11<=width
 return pow(int.from_bytes(encoded,'big'),exponent,modulus).to_bytes(width,'big')

def sha1(data):
 assert len(data)<=310
 original=len(data)*8;data=data+b'\x80';data+=b'\0'*((56-len(data)%64)%64)+original.to_bytes(8,'big')
 h=[0x67452301,0xefcdab89,0x98badcfe,0x10325476,0xc3d2e1f0]
 def rol(x,n):return ((x<<n)|(x>>(32-n)))&0xffffffff
 for offset in range(0,len(data),64):
  w=[int.from_bytes(data[offset+i:offset+i+4],'big') for i in range(0,64,4)]
  for i in range(16,80):w.append(rol(w[i-3]^w[i-8]^w[i-14]^w[i-16],1))
  a,b,c,d,e=h
  for i in range(80):
   if i<20:f=(b&c)|((~b)&d);k=0x5a827999
   elif i<40:f=b^c^d;k=0x6ed9eba1
   elif i<60:f=(b&c)|(b&d)|(c&d);k=0x8f1bbcdc
   else:f=b^c^d;k=0xca62c1d6
   a,b,c,d,e=(rol(a,5)+f+e+k+w[i])&0xffffffff,a,rol(b,30),c,d
  h=[(x+y)&0xffffffff for x,y in zip(h,[a,b,c,d,e])]
 return b''.join(x.to_bytes(4,'big') for x in h)

def signed_sha1(secret,exact_der):
 assert len(secret)==16 and len(exact_der) in (162,294)
 return format(int.from_bytes(sha1(secret+exact_der),'big',signed=True),'x').encode('ascii')
