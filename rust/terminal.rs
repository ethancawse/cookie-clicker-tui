use crate::sixel::Scratch;
use base64::{Engine, engine::general_purpose::STANDARD};
use napi::{Error,Result};
use napi_derive::napi;
use rayon::prelude::*;
use std::{fmt::Write, sync::OnceLock};

fn pool()->&'static rayon::ThreadPool {
    static POOL:OnceLock<rayon::ThreadPool>=OnceLock::new();
    POOL.get_or_init(|| rayon::ThreadPoolBuilder::new()
        .num_threads(std::thread::available_parallelism().map_or(1,|n|n.get().min(6)))
        .thread_name(|i|format!("tui-encode-{i}")).build().unwrap())
}

#[derive(Copy,Clone,Default,PartialEq)]
struct Cell { cp:u32, fg:i32, bg:i32, attr:u8 }

fn color(out:&mut String,c:i32,fg:bool) {
    let base = if fg {30} else {40};
    if c<0 { write!(out,"\x1b[{}m",base+9).unwrap(); }
    else { write!(out,"\x1b[{};2;{};{};{}m",base+8,(c>>16)&255,(c>>8)&255,c&255).unwrap(); }
}

#[derive(Default)]
struct Strip { pixels:Vec<u32>, codec:Scratch, out:String }

#[napi]
pub struct Terminal {
    w:usize, h:usize, cw:usize, ch:usize, pad:usize,
    text:Vec<Cell>, previous:Vec<u32>, visible:Vec<u8>,
    strips:Vec<Strip>, kitty_base:u32, images:Vec<bool>,
}

#[napi]
impl Terminal {
    #[napi(constructor)]
    pub fn new(width:u32,height:u32,cw:u32,ch:u32,kitty_base:u32)->Result<Self> {
        let (w,h,cw,ch)=(width as usize,height as usize,cw as usize,ch as usize);
        if w==0 || h==0 || w>16384 || h>16384 || cw>64 || ch>128 || (cw==0)!=(ch==0)
            || w*h>2_000_000 || w*h*cw*ch>16_777_216 {
            return Err(Error::from_reason("Unsupported terminal size"));
        }
        let pad = if ch==0 {0} else {(1..=6).find(|&n| (n*ch)%6==0).unwrap()-1};
        Ok(Self { w,h,cw,ch,pad,text:vec![Cell::default();w*h],previous:vec![0;w*h*cw*ch],
            visible:vec![0;w*h],strips:(0..h).map(|_|Strip::default()).collect(),
            kitty_base,images:vec![false;w.div_ceil(8)*h.div_ceil(3)] })
    }

    #[napi]
    pub fn clear_images(&mut self)->String {
        let mut out=String::new();
        for (id,active) in self.images.iter_mut().enumerate() {
            if *active { delete(&mut out,self.kitty_base+id as u32); *active=false; }
        }
        out
    }

    #[napi]
    pub fn frame(&mut self,codes:&[u32],fg:&[i32],bg:&[i32],attrs:&[u8],mask:&[u8],pixels:&[u32],full:bool)->Result<String> {
        let n=self.w*self.h;
        if [codes.len(),fg.len(),bg.len(),attrs.len(),mask.len()].iter().any(|&l|l!=n)
            || pixels.len()!=self.previous.len() || (self.cw==0 && mask.contains(&1)) {
            return Err(Error::from_reason("Inconsistent frame dimensions"));
        }
        let mut out=String::with_capacity(4096);
        out.push_str("\x1b[?2026h");
        let header=out.len();
        if full { out.push_str("\x1b[0m\x1b[2J\x1b[H"); }
        let (mut x,mut y,mut f,mut b,mut a)=(usize::MAX,usize::MAX,-2,-2,255);
        for i in 0..n {
            if mask[i]!=0 { continue; }
            let c=Cell { cp:codes[i],fg:fg[i],bg:bg[i],attr:attrs[i] };
            if !full && self.visible[i]==0 && c==self.text[i] {continue;}
            self.text[i]=c;
            if c.cp==0 {continue;}
            let (col,row)=(i%self.w,i/self.w);
            if x!=col || y!=row { write!(out,"\x1b[{};{}H",row+1,col+1).unwrap(); y=row; }
            if c.attr!=a {
                out.push_str("\x1b[0m");
                for (flag,style) in [(1,1),(2,2),(4,3),(8,4)] {
                    if c.attr&flag!=0 {write!(out,"\x1b[{style}m").unwrap();}
                }
                a=c.attr; f=-2; b=-2;
            }
            if f!=c.fg {f=c.fg; color(&mut out,f,true);}
            if b!=c.bg {b=c.bg; color(&mut out,b,false);}
            out.push(char::from_u32(c.cp).filter(|c|!c.is_control()).unwrap_or(' '));
            x=col+1+usize::from(col+1<self.w && codes[i+1]==0);
        }
        if self.cw!=0 {
            if self.kitty_base>0 { self.kitty(&mut out,mask,pixels,full); }
            else { self.sixel(&mut out,mask,pixels,full); }
        }
        self.visible.copy_from_slice(mask);
        if out.len()==header {out.clear();} else {out.push_str("\x1b[0m\x1b[?2026l");}
        Ok(out)
    }
}

impl Terminal {
    fn sixel(&mut self,out:&mut String,mask:&[u8],pixels:&[u32],full:bool) {
        let (w,h,cw,ch,pad)=(self.w,self.h,self.cw,self.ch,self.pad);
        let size=cw*ch;
        let last=&self.visible;
        pool().install(|| {
            self.strips.par_iter_mut().zip(self.previous.par_chunks_exact_mut(w*size))
            .enumerate().for_each(|(y,(row,prev))| {
                row.out.clear();
                let mut start=None;
                let src=&pixels[y*w*size..(y+1)*w*size];
                for x in 0..=w {
                    let i=y*w+x;
                    if x<w && mask[i]!=0 {
                        let new=&src[x*size..(x+1)*size];
                        let old=&mut prev[x*size..(x+1)*size];
                        if full || last[i]==0 || new!=old {
                            old.copy_from_slice(new);
                            start.get_or_insert(x);
                            continue;
                        }
                    }
                    if let Some(left)=start.take() {
                        let width=(x-left)*cw;
                        row.pixels.resize(width*ch,0);
                        for (v,line) in row.pixels.chunks_exact_mut(width).enumerate() {
                            for (k,cell) in line.chunks_exact_mut(cw).enumerate() {
                                let pos=(left+k)*size+v*cw;
                                cell.copy_from_slice(&src[pos..pos+cw]);
                            }
                        }
                        let skip=if y+1==h {pad} else {0};
                        write!(row.out,"\x1b[{};{}H",y+1-skip,left+1).unwrap();
                        row.codec.encode(&mut row.out,&row.pixels,width,skip*ch);
                    }
                }
            });
        });
        out.reserve(self.strips.iter().map(|s|s.out.len()).sum());
        for strip in &self.strips {out.push_str(&strip.out);}
    }

    // Stable tile IDs let the terminal keep unchanged textures. An alpha
    // of zero exposes native terminal text between sprites in the same tile.
    fn kitty(&mut self,out:&mut String,mask:&[u8],pixels:&[u32],full:bool) {
        let (cw,ch)=(self.cw,self.ch);
        let size=cw*ch;
        let mut rgba=Vec::new();
        let mut encoded=String::new();
        for (tile,placed) in self.images.iter_mut().enumerate() {
            let x=tile%self.w.div_ceil(8)*8;
            let y=tile/self.w.div_ceil(8)*3;
            let cols=(self.w-x).min(8);
            let rows=(self.h-y).min(3);
            let mut changed=full;
            let mut present=false;
            for j in 0..rows {
                for i in 0..cols {
                    let k=(y+j)*self.w+x+i;
                    changed |= self.visible[k]!=mask[k];
                    if mask[k]==0 {continue;}
                    present=true;
                    let new=&pixels[k*size..(k+1)*size];
                    let old=&mut self.previous[k*size..(k+1)*size];
                    if new!=old { changed=true; old.copy_from_slice(new); }
                }
            }
            if !changed {continue;}
            let id=self.kitty_base+tile as u32;
            if *placed {delete(out,id);}
            *placed=present;
            if !present {continue;}
            rgba.clear();
            for v in 0..rows*ch {
                for i in 0..cols {
                    let k=(y+v/ch)*self.w+x+i;
                    if mask[k]==0 { rgba.resize(rgba.len()+4*cw,0); continue; }
                    let start=k*size+(v%ch)*cw;
                    for p in &pixels[start..start+cw] {
                        rgba.extend_from_slice(&[(p>>16) as u8,(p>>8) as u8,*p as u8,255]);
                    }
                }
            }
            encoded.clear();
            STANDARD.encode_string(&rgba,&mut encoded);
            write!(out,"\x1b[{};{}H\x1b_Ga=T,q=2,f=32,i={id},s={},v={},c={cols},r={rows},C=1,",y+1,x+1,cols*cw,rows*ch).unwrap();
            for (i,chunk) in encoded.as_bytes().chunks(4096).enumerate() {
                if i>0 {out.push_str("\x1b_Gq=2,");}
                let more=usize::from((i+1)*4096<encoded.len());
                write!(out,"m={more};{}\x1b\\",std::str::from_utf8(chunk).unwrap()).unwrap();
            }
        }
    }
}

fn delete(out:&mut String,id:u32) {write!(out,"\x1b_Ga=d,d=I,i={id},q=2\x1b\\").unwrap();}
