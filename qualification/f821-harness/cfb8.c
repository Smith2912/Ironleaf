/* Original independent AES128/CFB8 fixture helper, libc only. No native provider.
 * Fixed-size caller state, <=4096 bytes/update; synthetic test secret only. */
#include <stdint.h>
#include <stddef.h>
#include <string.h>
struct cfb { uint8_t key[176]; uint8_t iv[16]; int encrypt; };
static uint8_t mul(uint8_t a,uint8_t b){uint8_t r=0;for(int i=0;i<8;i++){if(b&1)r^=a;a=(uint8_t)((a<<1)^((a&128)?0x1b:0));b>>=1;}return r;}
static uint8_t rot(uint8_t v,int n){return (uint8_t)((v<<n)|(v>>(8-n)));}
static uint8_t sub(uint8_t v){uint8_t r=1,p=v;unsigned e=254;while(e){if(e&1)r=mul(r,p);p=mul(p,p);e>>=1;}if(!v)r=0;return (uint8_t)(r^rot(r,1)^rot(r,2)^rot(r,3)^rot(r,4)^0x63);}
static uint8_t box[256];static int ready=0;
int cfb_init(struct cfb *s,const uint8_t *key,const uint8_t *iv,int encrypt){
 if(!s||!key||!iv||(encrypt!=0&&encrypt!=1))return 0;
 if(!ready){for(int i=0;i<256;i++)box[i]=sub((uint8_t)i);ready=1;}
 memcpy(s->key,key,16);memcpy(s->iv,iv,16);s->encrypt=encrypt;
 int n=16;uint8_t rc=1;
 while(n<176){uint8_t w[4];memcpy(w,s->key+n-4,4);if(n%16==0){uint8_t x=w[0];w[0]=box[w[1]]^rc;w[1]=box[w[2]];w[2]=box[w[3]];w[3]=box[x];rc=mul(rc,2);}for(int i=0;i<4;i++){s->key[n]=s->key[n-16]^w[i];n++;}}
 return 1;
}
static void block(const struct cfb *s,const uint8_t *input,uint8_t *out){
 uint8_t a[16],b[16];for(int i=0;i<16;i++)a[i]=input[i]^s->key[i];
 for(int r=1;r<=10;r++){
  for(int c=0;c<4;c++)for(int row=0;row<4;row++)b[4*c+row]=box[a[4*((c+row)%4)+row]];
  if(r!=10){for(int c=0;c<4;c++){int i=4*c;uint8_t x=b[i],y=b[i+1],z=b[i+2],w=b[i+3];a[i]=mul(x,2)^mul(y,3)^z^w;a[i+1]=x^mul(y,2)^mul(z,3)^w;a[i+2]=x^y^mul(z,2)^mul(w,3);a[i+3]=mul(x,3)^y^z^mul(w,2);}}
  else memcpy(a,b,16);
  for(int i=0;i<16;i++)a[i]^=s->key[16*r+i];
 }
 memcpy(out,a,16);
}
int cfb_update(struct cfb *s,const uint8_t *input,size_t n,uint8_t *output){
 if(!s||!input||!output||n>4096||!ready)return 0;
 for(size_t i=0;i<n;i++){uint8_t stream[16];block(s,s->iv,stream);output[i]=input[i]^stream[0];memmove(s->iv,s->iv+1,15);s->iv[15]=s->encrypt?output[i]:input[i];}
 return 1;
}
int cfb_known_answers(void){
 struct cfb s;uint8_t key[16],iv[16],out[16];for(int i=0;i<16;i++)key[i]=iv[i]=(uint8_t)i;
 const uint8_t plain[16]={0x00,0x11,0x22,0x33,0x44,0x55,0x66,0x77,0x88,0x99,0xaa,0xbb,0xcc,0xdd,0xee,0xff};
 const uint8_t aes[16]={0x69,0xc4,0xe0,0xd8,0x6a,0x7b,0x04,0x30,0xd8,0xcd,0xb7,0x80,0x70,0xb4,0xc5,0x5a};
 if(!cfb_init(&s,key,iv,1))return 0;
 block(&s,plain,out);if(memcmp(out,aes,16))return 0;
 const uint8_t k[16]={0x2b,0x7e,0x15,0x16,0x28,0xae,0xd2,0xa6,0xab,0xf7,0x15,0x88,0x09,0xcf,0x4f,0x3c};
 const uint8_t p[16]={0x6b,0xc1,0xbe,0xe2,0x2e,0x40,0x9f,0x96,0xe9,0x3d,0x7e,0x11,0x73,0x93,0x17,0x2a};
 const uint8_t c[16]={0x3b,0x79,0x42,0x4c,0x9c,0x0d,0xd4,0x36,0xba,0xce,0x9e,0x0e,0xd4,0x58,0x6a,0x4f};
 if(!cfb_init(&s,k,iv,1)||!cfb_update(&s,p,16,out)||memcmp(out,c,16))return 0;
 if(!cfb_init(&s,k,iv,0)||!cfb_update(&s,c,16,out)||memcmp(out,p,16))return 0;
 return 1;
}
