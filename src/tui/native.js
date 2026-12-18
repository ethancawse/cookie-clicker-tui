'use strict';

// Load the ABI-stable Rust module built for this OS and architecture.
// No binary is distributed with the source. Keep the JS path for systems
// without Rust and for independent differential tests.
const fs = require('node:fs');
const path = require('node:path');
const file = path.resolve(__dirname,'../../bin/terminal-'+process.platform+'-'+process.arch+'.node');
let addon = null;
if (process.env.CCTUI_RENDERER !== 'js' && fs.existsSync(file)) {
  addon = require(file);
  if (addon.rendererVersion() !== 1) throw Error('Rebuild the terminal with npm run build.');
}
if (!addon && process.env.CCTUI_RENDERER === 'rust') throw Error('Run npm run build first.');
module.exports = addon;
