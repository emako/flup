/* Run npm install then npm run build here. Set CHROME_PATH for a custom Chromium. */
const fs = require('node:fs');
const path = require('node:path');
const { chromium } = require('playwright-core');
const md = require('markdown-it')({html:false});
const root = path.resolve(__dirname, '../..');
const read = file => fs.readFileSync(path.join(__dirname, file), 'utf8').replace(/\r\n/g, '\n');
const names = fs.readdirSync(path.join(root, 'docs')).filter(n => /^\d\d-.*\.md$/.test(n)).sort();
const articles = ['README.md', ...names.map(n=>'docs/'+n)];
const diagrams = [];
const {locales,strings,shell,source}=require('./editions.cjs');
let lang;
function fluent(){
  const base=path.dirname(require.resolve('@fluentui/svg-icons/package.json'));
  const icons={
    home:'home',panel:'navigation',back:'arrow_left',external:'open',right:'chevron_right',
    left:'chevron_left',up:'chevron_up',arrow:'arrow_right',search:'search',print:'print',
    tag:'tag',book:'book_open',check:'checkmark_circle',grid:'grid',list:'list',
    route:'flowchart',box:'box',install:'arrow_download',update:'arrow_sync',layers:'layer',
    terminal:'code',flask:'beaker',reset:'history',release:'arrow_upload',start:'play_circle',
    change:'arrow_swap',shield:'shield_checkmark',copy:'copy',x:'dismiss',expand:'full_screen_maximize',
    git:'branch',dialog:'window',panelUI:'board',language:'translate'
  };
  const colors=['toolbox','arrow_square_down','arrow_sync','apps','code_block','clipboard_task','board','settings'];
  colors.forEach((name,i)=>icons['color'+(i+1)]=name);
  return '<!-- Fluent UI System Icons\n'+read('fluent-icons.LICENSE')+'-->\n'+
    Object.entries(icons).map(([key,name])=>{
      const type=key.startsWith('color')?'color':'regular';
      const svg=fs.readFileSync(path.join(base,'icons',name+'_24_'+type+'.svg'),'utf8');
      return svg.replace(/^<svg[^>]+>/,'<symbol id="i-'+key+'" viewBox="0 0 24 24">').replace('</svg>','</symbol>');
    }).join('');
}
const icon = n => `<svg class="i" aria-hidden="true"><use href="#i-${n}"/></svg>`;
const render = (tokens,i,opts,env,renderer) => renderer.renderToken(tokens,i,opts);
const rules = md.renderer.rules;
rules.link_open = (tokens,i,...rest)=>{
  const tok=tokens[i], href=tok.attrGet('href');
  if (/^https:/.test(href)){
    tok.attrSet('rel','noopener noreferrer');
    tok.attrSet('target','_blank');
    if (href.includes('/blob/')) tok.attrSet('class','ref');
  } else {
    const file=path.basename(href);
    if (href.endsWith('.md')) {
      const pos=articles.findIndex(n=>path.basename(n)===file);
      if (pos<0) throw new Error(href);
      tok.attrSet('href', pos?'#c'+pos:'#home');
    } else if (href.includes('lab/')){
      tok.attrSet('href','data:application/octet-stream;base64,'+
        fs.readFileSync(path.join(root,'lab',file)).toString('base64'));
      tok.attrSet('download',file);
    } else throw new Error(href);
  }
  return render(tokens,i,...rest);
};
rules.table_open = () => '<div class="tablebox" tabindex="0"><table>';
rules.table_close = () => '</table></div>';
rules.heading_open = (tokens,i,opts,env,renderer) => {
  if (env.id==='c2' && tokens[i+1].content.startsWith('xdialog ')) tokens[i].attrSet('id','xdialog');
  else if (tokens[i].tag!=='h1') tokens[i].attrSet('id',env.id+'-s'+(++env.count));
  return render(tokens,i,opts,env,renderer);
};
rules.fence = (tokens,i) => {
  const {info,content}=tokens[i];
  if(info==='mermaid') {
    const chart=content.replace(/^flowchart LR/, 'flowchart TB');
    return `<figure><button class="zoom">${icon('expand')}${strings[lang]['放大图示']}</button>@@FIG${diagrams.push(chart)-1}@@</figure>`;
  }
  return `<div class="code"><header>${md.utils.escapeHtml(info)}<button class="copy">${icon('copy')}${strings[lang]['复制']}</button></header><pre tabindex="0"><code>${md.utils.escapeHtml(content)}</code></pre></div>`;
};
const shapes=[];
function edition(template,locale){
  lang=locale;
  const options=Object.entries(locales).map(([value,label])=>`<option value="${value}" lang="${value}">${label}</option>`).join('');
  let html=shell(template,lang).replace('id="edition"', 'id="edition-'+lang+'"')
    .replace('@@LANGS@@',()=>options).replace('@@ART@@',()=>read('art.svg'));
  const body = articles.map((file,i)=>{
    let src=source(file,lang,read);
    const id=i?'c'+i:'notes';
    if(i) src=src.replace(/^\[[^\n]+\]\((?:\.\.\/)*README\.md\).*$/m,'');
    const shape=(src.match(/^#+ /gm)||[]).join('|');
    if(locale==='zh-CN')shapes[i]=shape;
    if(shape!==shapes[i])throw Error('Section mismatch: '+lang+' '+file);
    return `<article class="prose" id="${id}" ${i?'hidden':''}>${md.render(src,{id,count:0})}</article>`;
  });
  body[7]=body[7].replace('</h1>',()=>'</h1>'+shell(read('frames.html'),lang));
  html=html.replace('@@ARTICLES@@',()=>body.slice(1).join('')).replace('@@NOTES@@',()=>body[0])
    .replace(/<h3 id="xdialog">.*?<\/h3>/,h=>h+shell(read('dialog.html'),lang));
  if (!html.includes('id="dialogDemo"')) throw Error('Missing xdialog section');
  return html;
}
async function build(){
  const frames=JSON.parse(read('../../lab/fluent/frames.json'));
  if (frames.length!==48)throw Error('Missing Fluent frames');
  const data=value=>JSON.stringify(value).replaceAll('<','\\u003c');
  let html=read('page.html').replace(/<template id="edition">[\s\S]*?<\/template>/,template=>
      Object.keys(locales).map(code=>edition(template,code)).join('\n'))
    .replace('@@ICONS@@',fluent).replace('@@CSS@@',()=>read('style.css'))
    .replace('@@FRAMES@@',()=>data(frames)).replace('@@STRINGS@@',()=>data(strings))
    .replace('@@JS@@',()=>read('main.js'));
  const browser=await chromium.launch(process.env.CHROME_PATH ? {executablePath:process.env.CHROME_PATH}:{channel:'chrome'});
  try {
    const page=await browser.newPage();
    await page.addScriptTag({path:path.join(path.dirname(require.resolve('mermaid')),'mermaid.min.js')});
    const svgs=await page.evaluate(async sources=>{
      mermaid.initialize({startOnLoad:false,theme:'base',fontFamily:'Segoe UI Variable, Segoe UI, Microsoft YaHei, sans-serif',
        themeVariables:{darkMode:true,background:'#292929',primaryColor:'#163d5d',
          primaryTextColor:'#ffffff',primaryBorderColor:'#60cdff',lineColor:'#9cdfff',
          secondaryColor:'#353535',tertiaryColor:'#272727',clusterBkg:'#242424',clusterBorder:'#555555',
          actorBkg:'#174873',actorBorder:'#488ed1',actorTextColor:'#ffffff',actorLineColor:'#616161',
          signalColor:'#60cdff',signalTextColor:'#ffffff',noteBkgColor:'#393939',noteTextColor:'#ffffff',
          noteBorderColor:'#747474',labelBoxBkgColor:'#353535',labelTextColor:'#ffffff',loopTextColor:'#ffffff'},
        flowchart:{htmlLabels:false},sequence:{mirrorActors:false,showSequenceNumbers:true}});
      const results=[];
      for(const [i,source] of sources.entries()){
        const {svg}=await mermaid.render('figure'+i,source);
        const div=document.createElement('div');
        div.innerHTML=svg;
        const fig=div.querySelector('svg');
        fig.removeAttribute('style');
        // Mermaid repeats marker identifiers between sequence diagrams.
        let xml=fig.outerHTML;
        for(const el of fig.querySelectorAll('[id]')){
          const id=el.id, dest='f'+i+'-'+id;
          xml=xml.replaceAll('id="'+id+'"','id="'+dest+'"').replaceAll('#'+id+')','#'+dest+')');
        }
        results.push(xml);
      }
      return results;
    },diagrams);
    svgs.forEach((svg,i)=>html=html.replace('@@FIG'+i+'@@',()=>svg));
  } finally { await browser.close(); }
  if (/@@\w+@@/.test(html)) throw Error('Unresolved template');
  fs.writeFileSync(path.join(root,'index.html'),html);
  console.log('Built index.html · '+diagrams.length+' diagrams · '+names.length+' chapters');
}
build().catch(e=>{console.error(e);process.exitCode=1});
