'use strict';
const $=s=>document.querySelector(s), all=s=>[...document.querySelectorAll(s)];
const messages=JSON.parse($('#strings').textContent);
const localeURL=new URL(location.href);
let lang=localeURL.searchParams.get('lang');
if(!Object.hasOwn(messages,lang)){
  try{lang=localStorage.getItem('flup-language')}catch{}
  if(!Object.hasOwn(messages,lang))lang='zh-CN';
}
document.documentElement.lang=lang;
const t=key=>messages[lang][key]??key;
$('#content').append($('#edition-'+lang).content.cloneNode(true));
$('#lang').value=lang;
$('#lang').onchange=e=>{
  const code=e.target.value;
  try{localStorage.setItem('flup-language',code)}catch{}
  localeURL.searchParams.set('lang',code);
  const active=all('.doc article:not([hidden]) :is(h2,h3,h4)').filter(h=>h.getBoundingClientRect().top<124).pop();
  localeURL.hash=active?.id||current;
  for(const el of all('main select, .simulator input')){
    const belongs=el.closest('article,section')?.id===current;
    if(!belongs)localeURL.searchParams.delete(el.id);
    else localeURL.searchParams.set(el.id,el.type==='checkbox'?Number(el.checked):el.value);
  }
  location.href=localeURL.href;
};
for(const el of all('main select, .simulator input')){
  const value=localeURL.searchParams.get(el.id);
  if(value===null)continue;
  if(el.type==='checkbox')el.checked=value==='1';
  else if(el.type==='range'||[...el.options].some(o=>o.value===value))el.value=value;
}
const icon=id=>`<svg class="i" aria-hidden="true"><use href="#i-${id}"/></svg>`;
all('[data-i]').forEach(el=>el.outerHTML=icon(el.dataset.i));
const chapters=[
 ['home','home',t('架构概览')],
 ['c1','box',t('打包与产物'),t('从发布目录生成 Full、Delta 和 Setup，解析安装包的二进制布局。')],
 ['c2','install',t('Windows 安装与卸载'),t('追踪 xdialog 自绘与回退、Setup 安装、快捷方式和卸载。')],
 ['c3','update',t('自动更新机制'),t('从 SDK 选包到目录切换，定位更新失败的关键窗口。')],
 ['c4','layers',t('flup 架构设计'),t('定义组件边界、包格式、签名清单与可信更新源。')],
 ['c5','terminal',t('运行时与故障恢复'),t('用双槽状态记录、进程交接与健康确认实现版本回退。')],
 ['c6','flask',t('实验与验证'),t('复现真实打包、差分还原与 15 项恢复模型测试。')],
 ['c7','dialog',t('Fluent 自绘实现'),t('检查真实渲染帧，追踪尺寸计算、文本测量和 Direct2D 绘制。')],
 ['c8','panelUI',t('安装器 UI 框架'),t('从输入与无障碍到页面状态机，设计可恢复的安装界面。')],
 ['lab','reset',t('故障恢复模拟')]
];
const groups={0:'',1:t('Velopack 实现'),4:t('flup 设计'),6:t('实验室'),7:'xdialog · Fluent'};
const num=n=>String(n).padStart(2,'0');
$('nav').innerHTML=chapters.map(([id,ic,title],i)=>
  (groups[i]?`<div class="group">${groups[i]}</div>`:'')+
  `<a href="#${id}">${icon(ic)}${title}${id==='c7'?'<em>'+t('实测')+'</em>':''}</a>`).join('');
$('#cards').innerHTML=chapters.slice(1,-1).map(([id,ic,title,desc],i)=>
 `<a href="#${id}" class="card box color${i+1}"><div class="symbol">${icon('color'+(i+1))}</div><small>${num(i+1)}</small><h3>${title}</h3><p>${desc}</p>${icon('right')}</a>`).join('');
const flows=[
 [
  ['box',t('打包'),t('生成发布产物'),t('vpk 将应用文件封装为 Full，再把完整包嵌入 Setup.exe。存在旧版时，还可以生成差分包。'),'c1-s2'],
  ['release',t('发布'),t('构建更新索引'),t('分发端用 releases.win.json 描述可下载的 Full 和 Delta，客户端根据渠道读取索引。'),'c1-s13'],
  ['install',t('安装'),t('显示进度并安装'),t('Windows 10/11 默认优先用 xdialog 自绘 Fluent 对话框，初始化或首帧失败时回退 Win32 TaskDialog。'),'xdialog'],
  ['start',t('启动'),t('解析本地安装状态'),t('应用启动时 SDK 先处理快速钩子，再判断是否存在已下载、尚未应用的新版本。'),'c2-s9'],
  ['update',t('检查更新'),t('选择下载策略'),t('UpdateManager 比较已装版本、本地 Full 和远程目标，结合差分链长度及体积选择下载路径。'),'c3-s2'],
  ['change',t('应用更新'),t('替换 current 目录'),t('第二次改名失败时，预览版会尝试恢复旧目录。若恢复也失败，保留备份供修复。进程突然退出仍可能中断切换。'),'c3-s5']
 ],[
  ['box',t('构建'),t('创建签名清单'),t('固定产品和目标架构，签署可执行文件并生成逐文件清单。独立 Full 与 Setup 复用相同载荷。'),'c4-s5'],
  ['release',t('发布'),t('发布可信更新源'),t('先上传不可变对象，再切换签名 feed。客户端检查产品、架构、有效期和发布序号。'),'c4-s7'],
  ['shield',t('验证'),t('验证候选文件树'),t('先校验下载对象，再依据签名清单逐文件验证。版本 B 在独立目录中准备，不覆盖 A。'),'c4-s9'],
  ['change',t('交接'),t('协调旧进程退出'),t('维护进程持有独占锁，重新核对计划并等待旧版退出。遇到未保存工作时延期。'),'c5-s9'],
  ['start',t('试运行'),t('记录 trial 并等待 Ready'),t('另一槽记录试运行版本 B 和回退点 A。新版尚未获得正式写入业务数据的许可。'),'c5-s2'],
  ['check',t('提交'),t('依据健康状态决定版本'),t('新版就绪并通过兼容检查后写入 stable。若提交前中断，Launcher 优先找回已验证的旧版。'),'lab']
 ]
];
let mode=0,step=0;
function selectStep(m,s){
  mode=m;step=s;
  all('#modes button').forEach((b,i)=>b.setAttribute('aria-pressed',m===i));
  if(!$('#steps').children.length || $('#steps').dataset.mode!==String(m)){
    $('#steps').dataset.mode=m;
    $('#steps').innerHTML=flows[m].map(([ic,name],i)=>`<button data-step="${i}"><span>${icon(ic)}</span>${name}</button>`).join('');
  }
  all('#steps button').forEach((b,i)=>b.setAttribute('aria-pressed',s===i));
  const [,,name,desc,to]=flows[m][s];
  $('#position').textContent=num(s+1)+' / 06';
  $('#stepName').textContent=name;
  $('#stepInfo').textContent=desc;
  $('#learn').href='#'+to;
  $('#learn').innerHTML=(to==='lab'?t('模拟故障'):t('查看详解'))+icon('arrow');
}
all('#modes button').forEach((b,i)=>b.onclick=()=>selectStep(i,step));
$('#steps').onclick=e=>{const b=e.target.closest('button');if(b)selectStep(mode,+b.dataset.step)};
selectStep(0,0);
all('.view button').forEach((b,i)=>b.onclick=()=>{
  $('#cards').classList.toggle('list',i===1);
  all('.view button').forEach(el=>el.setAttribute('aria-pressed',el===b));
});
const phone=matchMedia('(max-width: 930px)');
$('#back').onclick=()=>{if(current!=='home')location.hash='home'};
const closeNav=()=>document.body.classList.remove('open');
$('#menu').onclick=()=>document.body.classList.toggle(phone.matches?'open':'collapsed');
$('#shade').onclick=closeNav;
$('nav').onclick=closeNav;
$('.brand').onclick=closeNav;
$('#print').onclick=()=>window.print();
$('#toTop').onclick=()=>window.scrollTo({top:0,behavior:'smooth'});
let current,headings=[];
function onScroll(){
  const max=document.documentElement.scrollHeight-innerHeight;
  $('#progress').style.width=(max>0?100*scrollY/max:0)+'%';
  $('#toTop').hidden=scrollY<460;
  if(!headings.length)return;
  let sel=headings[0];
  for(const h of headings)if(h.getBoundingClientRect().top<122||scrollY>=max-1)sel=h;
  all('#toc a').forEach(a=>a.classList.toggle('active',a.hash==='#'+sel.id));
}
function go(){
  const target=document.getElementById(location.hash.slice(1));
  const page=target?.closest('article,section');
  const id=page && page.id!=='notes'?page.id:'home';
  const idx=chapters.findIndex(row=>row[0]===id);
  if(idx<0)return;
  closeNav();
  if(current!==id){
    current=id;
    $('#back').disabled=id==='home';
    const reading=idx>=1&&id!=='lab';
    $('#home').hidden=id!=='home';
    $('#lab').hidden=id!=='lab';
    $('#reader').hidden=!reading;
    all('.doc article').forEach(a=>a.hidden=a.id!==id);
    $('#crumbName').textContent=chapters[idx][2];
    document.title='flup · '+(idx?chapters[idx][2]:t('Windows 安装与更新架构'));
    all('nav a').forEach((a,i)=>{if(i===idx)a.setAttribute('aria-current','page');else a.removeAttribute('aria-current')});
    headings=[];
    if(reading){
      $('#docType').textContent='CHAPTER '+num(idx)+'　/　'+(idx<=3?groups[1]:idx<6?groups[4]:idx===6?groups[6]:groups[7]);
      headings=all('#'+id+' :is(h2,h3,h4)');
      $('#toc').innerHTML=headings.map(h=>`<a href="#${h.id}" class="${h.localName}">${h.innerHTML}</a>`).join('');
      const prev=chapters[idx-1],next=chapters[idx+1];
      $('#pager').innerHTML=`<a href="#${prev[0]}">${icon('left')}${prev[2]}</a><a href="#${next[0]}">${next[2]}${icon('right')}</a>`;
    }
  }
  if(target && target!==page)target.scrollIntoView({block:'start'});else window.scrollTo(0,0);
  onScroll();
}
window.addEventListener('hashchange',go);
window.addEventListener('scroll',onScroll,{passive:true});
window.addEventListener('resize',onScroll);
document.addEventListener('click',e=>{
  const a=e.target.closest('a');
  if(a?.hash && a.getAttribute('href')===location.hash)go();
});
const samples=[
 [t('A 正常运行'),t('空'),'g1 · stable A'],
 [t('B 已封存，试用记录写到一半'),t('写入中断'),'g1 · stable A'],
 [t('已写入试用记录，启动 B'),'g2 · trial B → A','g1 · stable A'],
 [t('B 已发送 Ready，尚未提交'),'g2 · trial B → A','g1 · stable A'],
 [t('提交 B 时记录只写了一半'),'g2 · trial B → A',t('写入中断')],
 [t('B 的提交记录已刷盘'),'g2 · trial B → A','g3 · stable B → A'],
 [t('正在同步快捷方式与卸载项'),'g2 · trial B → A','g3 · stable B → A']
];
const slider=$('#fault');
function simulate(){
  const i=+slider.value,[title,...slots]=samples[i];
  const invalid=$('#badBoth').checked, badA=$('#badA').checked,badB=$('#badB').checked;
  $('#prevStep').disabled=i===0;$('#nextStep').disabled=i===samples.length-1;
  $('#labStage').textContent=num(i+1)+' / 07　'+title;
  $('#slots').innerHTML=slots.map((s,j)=>`<div><small>STATE.${j}</small><strong>${invalid?t('记录损坏'):s}</strong></div>`).join('');
  const b=!invalid && i>=5 && !badB, a=!b && !invalid && !badA;
  const reason=invalid?t('两个状态槽都不可验证，禁止猜测可执行版本。'):b?t('最高有效记录为 g3，稳定版 B 的文件完整。'):!a?t('没有可验证的已确认版本。保留现场并引导用户修复。'):i>=5?t('新版文件损坏，根据 g3 的 previous 引用回退至 A。'):i>=2?t('试用记录 g2 中的 previous 指向 A。即使 B 已就绪，也必须等到稳定记录落盘才生效。'):t('旧版 A 仍由最后一份有效的稳定记录授权。');
  $('#result').className=b||a?'':'warn';
  $('#result').innerHTML=`<strong>${t('恢复结果')}　${b?t('启动新版 B'):a?t('启动旧版 A'):t('需要修复')}</strong><p>${reason}</p>`;
}
all('.simulator input').forEach(e=>e.oninput=simulate);
$('#prevStep').onclick=()=>{slider.stepDown();simulate()};
$('#nextStep').onclick=()=>{slider.stepUp();simulate()};
$('#reset').onclick=()=>{slider.value=3;all('fieldset input').forEach(e=>e.checked=false);simulate()};
simulate();
const zoom=$('#zoom');
let scale=100;
function resizeChart(delta){
  scale=Math.max(50,Math.min(250,scale+delta));
  $('#scale').textContent=scale+'%';
  $('#canvas svg').style.width=scale+'%';
}
$('#larger').onclick=()=>resizeChart(25);
$('#smaller').onclick=()=>resizeChart(-25);
let original;
all('.zoom').forEach(b=>b.onclick=()=>{
  original=b.parentNode;
  $('#canvas').append(original.querySelector('svg:not(.i)'));
  zoom.showModal(); scale=100;resizeChart(0);
  $('#canvas').scrollTo(0,0);
});
zoom.onclose=()=>original.append($('#canvas svg'));
all('dialog').forEach(d=>{
 d.querySelector('.close').onclick=()=>d.close();
 d.onclick=e=>{if(e.target===d)d.close()};
});
all('.copy').forEach(b=>b.onclick=async()=>{
 const code=b.closest('.code').querySelector('code');
 try{await navigator.clipboard.writeText(code.textContent);b.innerHTML=icon('check')+t('已复制')}
 catch{window.getSelection().selectAllChildren(code);b.textContent=t('请按 Ctrl+C')}
 setTimeout(()=>b.innerHTML=icon('copy')+t('复制'),1800);
});

function routeDialog(){
  const mode=$('#entry').value, auto=mode==='auto',old=$('#platform').value==='old',draw=$('#render').value;
  $('#platform').disabled=!auto;
  $('#render').disabled=!(mode==='fluent'||auto&&!old);
  const win32='Win32 · TaskDialogIndirect';
  let outcome;
  if(mode==='silent')outcome=[t('无进度窗口 · NoopProgressReporter'),t('静默进度直接返回空实现，不创建对话框。')];
  else if(mode==='image')outcome=[t('SplashWindow · 独立窗口'),t('启动图使用专用窗口。其他消息与进度框仍按各自入口决定后端。')];
  else if(mode==='msi')outcome=[win32,t('WiX DLL 在 EarlyBootstrap 中调用 init_win32_direct，绕过自绘事件循环。')];
  else if(auto&&old)outcome=[win32,t('系统主版本低于 10，Auto 直接选择系统对话框，不尝试创建 Direct2D 表面。')];
  else if(draw==='gpu'||draw==='cpu')outcome=['Fluent · Direct2D + DirectWrite',
    draw==='gpu'?t('自绘窗口使用默认 HWND 渲染目标。正常情况下由硬件加速，无需独立的 DX11 功能级别检查。'):t('Direct2D 默认目标可以使用软件渲染。只要窗口和首帧正常，仍显示 Fluent 对话框。')];
  else if(auto)outcome=[t('回退到 ')+win32,draw==='loop'?t('自绘事件循环未能启动，改为安装系统对话框处理器。'):t('请求和回调仍在，当前请求转交系统对话框。本会话后续新对话框也使用 Win32。')];
  else outcome=[t('自绘失败 · 不自动回退'),t('显式选择 Fluent 时 fallback 为 false，调用方需要处理不可用或显示失败的结果。')];
  $('#routing strong').textContent=outcome[0];
  $('#routing p').textContent=outcome[1];
}
all('#dialogDemo select').forEach(el=>el.onchange=routeDialog);
$('#demoReset').onclick=()=>{all('#dialogDemo select').forEach(el=>el.selectedIndex=0);routeDialog()};
routeDialog();
const frames=JSON.parse($('#frames').textContent).filter(f=>f.lang===lang);
function updateCapture(){
  const f=frames.find(item=>item.state===$('#scene').value && item.scale===+$('#dpi').value);
  const img=$('#nativeFrame');
  img.src='data:image/png;base64,'+f.png;
  img.width=f.width;
  img.alt=f.tree.split('\n')[0];
  $('#a11y').textContent=f.tree;
  $('.frameFacts').textContent=[f.width+' × '+f.height+' px',...f.rects.map((r,i)=>'button['+i+'] = ('+r.join(', ')+')')].join('  ·  ');
}
$('#scene').onchange=$('#dpi').onchange=updateCapture;
updateCapture();
const finder=$('#finder'),query=$('#query'),matches=$('#matches');
const index=[];
for(const article of all('article')){
  let rec;
  const id=article.id==='notes'?'home':article.id;
  for(const el of article.children){
    if(el.matches('h1,h2,h3,h4')){
      rec={title:el.textContent,id:el.id||id,chapter:chapters.find(c=>c[0]===id)[2],body:''};
      index.push(rec);
    }else if(rec) rec.body+=' '+el.textContent.replace(/\s+/g,' ');
  }
}
let selected=0;
function focusMatch(i){
 const rows=[...matches.children];
 if(!rows.length)return;
 selected=(i+rows.length)%rows.length;
 rows.forEach((el,j)=>el.classList.toggle('sel',selected===j));
 rows[selected].scrollIntoView({block:'nearest'});
}
function highlight(el,value,key){
  const i=value.toLowerCase().indexOf(key);
  if(!key||i<0){el.textContent=value;return}
  const mark=document.createElement('mark');
  mark.textContent=value.slice(i,i+key.length);
  el.append(value.slice(0,i),mark,value.slice(i+key.length));
}
function find(){
 const key=query.value.trim().toLowerCase();
 matches.replaceChildren();
 const rows=index.filter(r=>!key?r.id.length===2:(r.title+r.body).toLowerCase().includes(key))
  .sort((a,b)=>Number(b.title.toLowerCase().includes(key))-Number(a.title.toLowerCase().includes(key)));
 $('#found').textContent=key?rows.length+t(' 个匹配章节'):t('快速跳转');
 if(!rows.length)matches.textContent=t('没有找到相关内容，请尝试其他关键词。');
 for(const r of rows){
   const el=document.createElement('a');
   el.href='#'+r.id;
   const title=document.createElement('b'),desc=document.createElement('span');
   highlight(title,r.title,key);
   const start=Math.max(0,r.body.toLowerCase().indexOf(key)-24);
   highlight(desc,r.chapter+' · '+(start?'…':'')+r.body.slice(start,start+90),key);
   el.append(title,desc);el.onclick=()=>finder.close();matches.append(el);
 }
 focusMatch(0);
}
$('#find').onclick=()=>{finder.showModal();query.value='';query.focus();find()};
query.oninput=find;
query.onkeydown=e=>{
  if(e.isComposing)return;
  if(e.key==='ArrowDown'||e.key==='ArrowUp'){e.preventDefault();focusMatch(selected+(e.key==='ArrowDown'?1:-1))}
  if(e.key==='Enter')matches.children[selected]?.click();
};
document.addEventListener('keydown',e=>{
  if(e.key==='Escape')closeNav();
  if(!zoom.open && !finder.open && (((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='k')||e.key==='/')){
    e.preventDefault();$('#find').click();
  }
});
history.scrollRestoration='manual';
go();
