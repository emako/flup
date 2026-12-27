const fs=require('node:fs');
const path=require('node:path');
const convert=require('opencc-js').Converter({from:'cn',to:'twp'});
const replacements=require('./zh-TW.json');
const keys=require('./ui.json');
const locales={'zh-CN':'简体中文','zh-TW':'繁體中文',ja:'日本語',en:'English'};
const files=path.resolve(__dirname,'../../docs');
function traditional(text){
  // Preserve exact test file names and URLs, including CJK path components.
  const protectedParts=[];
  let s=text.replace(/测试 data\.bin|https:\/\/[^\s)]+/g,x=>'@@P'+(protectedParts.push(x)-1)+'@@');
  for(const [a,b] of Object.entries(replacements)){
    s=s.replaceAll(a,()=> '@@P'+(protectedParts.push(b)-1)+'@@');
  }
  return convert(s).replace(/@@P(\d+)@@/g,(_,i)=>protectedParts[i]);
}
const strings={};
for(const lang of Object.keys(locales)){
  strings[lang]={};
  for(const [k,row] of Object.entries(keys)){
    const value=lang==='zh-CN'?k:lang==='zh-TW'?traditional(k):row[lang];
    if(!value)throw Error('Missing UI text in '+lang+': '+k);
    strings[lang][k]=value;
  }
}
function shell(text,lang) {
  // Whole text nodes and accessible labels only. Never translate code fragments.
  const result=text.replace(/(>|=")([^<>"\n]*[\u4e00-\u9fff][^<>"\n]*)(?=<|")/g,(_,delimiter,part)=>{
    const key=part.trim(),value=strings[lang][key];
    if(!value)throw Error('Untranslated template text: '+key);
    return delimiter+part.replace(key,value);
  });
  return result;
}
function source(file,lang,read){
  let text=read('../../'+file);
  if(file==='README.md')text=text.slice(text.indexOf('## 对架构'));
  if(lang==='zh-TW')return traditional(text);
  if(lang==='zh-CN')return text;
  const translated=path.join(files,lang,path.basename(file));
  return fs.readFileSync(translated,'utf8').replace(/\r\n/g,'\n');
}
module.exports={locales,strings,shell,source};
