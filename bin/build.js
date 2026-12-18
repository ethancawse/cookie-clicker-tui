'use strict';
const fs = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const root = path.resolve(__dirname,'..');
const target = path.resolve(root,process.env.CARGO_TARGET_DIR || 'target');
const args = ['build','--release','--locked','--target-dir',target];
if (process.argv.includes('--cpu-only')) args.push('--no-default-features');
const build = spawnSync('cargo',args,{cwd:root,stdio:'inherit',windowsHide:true});
if (build.error) throw build.error;
if (build.status !== 0) process.exit(build.status || 1);
const file = process.platform === 'win32' ? 'cookie_terminal.dll' :
  process.platform === 'darwin' ? 'libcookie_terminal.dylib' : 'libcookie_terminal.so';
const dst = path.join(__dirname,'terminal-'+process.platform+'-'+process.arch+'.node');
const tmp = dst+'.'+process.pid+'.node';
fs.copyFileSync(path.join(target,'release',file),tmp);
try {
  const check = spawnSync(process.execPath,['-e','process.exit(require(process.argv[1]).rendererVersion()===1?0:1)',tmp],{stdio:'inherit',windowsHide:true});
  if (check.status!==0) throw Error('Rust renderer load failed');
  fs.renameSync(tmp,dst);
} finally {
  if (fs.existsSync(tmp)) fs.unlinkSync(tmp);
}
console.log('Built '+dst);
