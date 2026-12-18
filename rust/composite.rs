//! A batch contains references to packed ARGB sprites and an ordered list
//! of blits. Cells are independent. The first-command index handles cells
//! that were overwritten by a native text layer midway through a frame.
use napi::{bindgen_prelude::Uint32Array,Error,Result};
use napi_derive::napi;

pub struct Draw {
    pub sprite:usize, pub w:usize, pub h:usize, pub x:i32, pub y:i32,
    pub x0:usize,pub y0:usize,pub x1:usize,pub y1:usize,
    pub flip:bool,pub opacity:usize,
}
pub struct Batch<'a> {
    pub cols:usize,pub cw:usize,pub ch:usize,
    pub draws:Vec<Draw>, pub sprites:&'a [Uint32Array],
    pub alpha:Vec<u32>,pub first:&'a [u32],pub mask:&'a [u8],
}
fn alpha(out:&mut Vec<u32>,scale:f64) {
    for i in 0..256 {
        let opacity=i as f64*scale;
        out.push(if opacity<4. {0} else {(opacity*(256./255.)).round().min(256.) as u32});
    }
}

#[inline(always)]
fn over(fg:u32,bg:u32,a:u32)->u32 {
    let b=256-a;
    let rb=((fg&0xff00ff)*a+(bg&0xff00ff)*b)>>8;
    let g=((fg&0xff00)*a+(bg&0xff00)*b)>>8;
    (rb&0xff00ff)|(g&0xff00)
}

impl Batch<'_> {
    pub fn cpu(&self,colors:&mut [u32]) {
        let (cw,ch)=(self.cw,self.ch);
        let size=cw*ch;
        for (order,d) in self.draws.iter().enumerate() {
            let src=&self.sprites[d.sprite];
            let table=&self.alpha[d.opacity..d.opacity+256];
            for y in d.y0..d.y1 {
                let top=(y*ch) as i32-d.y;
                let v0=(-top).max(0);
                let v1=(ch as i32).min(d.h as i32-top);
                for x in d.x0..d.x1 {
                    let cell=y*self.cols+x;
                    if self.mask[cell]==0 || self.first[cell] as usize>order {continue;}
                    let left=(x*cw) as i32-d.x;
                    let u0=(-left).max(0);
                    let u1=(cw as i32).min(d.w as i32-left);
                    if u0>=u1 {continue;}
                    let count=(u1-u0) as usize;
                    for v in v0..v1 {
                        let row=(v+top) as usize*d.w;
                        let sx=(left+u0) as usize;
                        let pos=cell*size+v as usize*cw+u0 as usize;
                        let line=&mut colors[pos..pos+count];
                        if d.flip {
                            for (j,p) in line.iter_mut().enumerate() {
                                let fg=src[row+d.w-1-sx-j];
                                *p=over(fg,*p,table[(fg>>24) as usize]);
                            }
                        } else {
                            for (&fg,p) in src[row+sx..row+sx+count].iter().zip(line) {
                                *p=over(fg,*p,table[(fg>>24) as usize]);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[napi]
#[allow(clippy::too_many_arguments)]
pub fn compose(colors:&mut [u32],mask:&[u8],first:&[u32],sprites:Vec<Uint32Array>,
    ops:&[f64],cols:u32,cw:u32,ch:u32,gpu:bool)->Result<bool> {
    let (cols,cw,ch)=(cols as usize,cw as usize,ch as usize);
    if cols==0 || cw==0 || ch==0 || cw>64 || ch>128 || mask.len()%cols!=0 ||
       first.len()!=mask.len() || colors.len()!=mask.len()*cw*ch || ops.len()%11!=0 {
        return Err(Error::from_reason("Invalid frame"));
    }
    let mut batch=Batch{cols,cw,ch,draws:Vec::with_capacity(ops.len()/11),
        sprites:&sprites,alpha:vec![],first,mask};
    alpha(&mut batch.alpha,1.);
    for op in ops.chunks_exact(11) {
        let mut opacity=0;
        if op[9]!=1. {
            opacity=batch.alpha.len();
            alpha(&mut batch.alpha,op[9]);
        }
        let d=Draw{sprite:op[0] as usize,w:op[1] as usize,h:op[2] as usize,x:op[3] as i32,y:op[4] as i32,
            x0:op[5] as usize,y0:op[6] as usize,x1:op[7] as usize,y1:op[8] as usize,opacity,flip:op[10]!=0.};
        if d.sprite>=sprites.len() || d.w>1_000_000 || d.h>1_000_000 || d.w*d.h!=sprites[d.sprite].len()
            || d.x1>cols || d.y1>mask.len()/cols || d.x.unsigned_abs()>1_000_000 || d.y.unsigned_abs()>1_000_000 {
            return Err(Error::from_reason("Invalid sprite"));
        }
        batch.draws.push(d);
    }
    #[cfg(feature="gpu")]
    if gpu && crate::gpu::draw(&batch,colors) { return Ok(true); }
    let _=gpu;
    batch.cpu(colors);
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alpha_edges() {
        assert_eq!(over(0xffff0000,0x0000ff,128),0x7f007f);
        assert_eq!(over(0xffffff,0x123456,0),0x123456);
        assert_eq!(over(0xffffffff,0,256),0xffffff);
    }
}
