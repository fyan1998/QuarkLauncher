'use strict';
const $ = s => document.querySelector(s);
const icons = {
 cloud:'M6 18a5 5 0 1 1 1-10 6 6 0 0 1 11 2 4 4 0 0 1 0 8Z',
 files:'M3 7V5a2 2 0 0 1 2-2h5l3 3h6a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7ZM3 9h18',
 transfers:'M8 4v16m-5-5 5 5 5-5m3 5V4m-5 5 5-5 5 5',
 settings:'M3 6h5m4 0h9M3 18h10m4 0h4M10 4a2 2 0 1 0 .001 4A2 2 0 0 0 10 4M15 16a2 2 0 1 0 .001 4A2 2 0 0 0 15 16',
 download:'M12 3v12m-5-5 5 5 5-5M4 15v4a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-4',
 search:'M10 3a7 7 0 1 0 0 14 7 7 0 1 0 0-14m5 12 6 6',
 back:'M19 12H5m6-6-6 6 6 6', right:'m9 6 6 6-6 6',
 refresh:'M20 10a8 8 0 1 0-1 7M20 4v6h-6',
 file:'M6 3h8l5 5v13H5V3Zm8 0v6h5M9 14h6m-6 3h4',
 photo:'M4 4h16v16H4ZM4 16l5-5 5 5 3-3 3 3M15 8h1',
 video:'M3 6h12v12H3Zm12 4 6-3v10l-6-3',
 archive:'M4 4h16v5H4Zm1 5v11h14V9m-9 4h4',
 close:'M6 6l12 12M6 18 18 6', pause:'M8 5v14m8-14v14', play:'M7 4v16l13-8Z',
 logout:'M10 4H4v16h6m-1-8h12m-5-5 5 5-5 5', up:'M12 20V4m-6 6 6-6 6 6',
};
const svg = n => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${icons[n]}"/></svg>`;
const esc = v => String(v??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const post = (action,x={}) => window.webkit.messageHandlers.drive.postMessage(JSON.stringify({action,...x}));
const size = n => {
 const i=Math.min(4, Math.floor(Math.log(Math.max(1,n))/Math.log(1024)));
 return (n/1024**i).toFixed(i?i>2?2:1:0)+' '+['B','KiB','MiB','GiB','TiB'][i];
};
const progress = n => `<div class="track"><i style="width:${Math.min(100,Math.max(0,n))}%"></i></div>`;
const names={files:'全部文件',transfers:'传输中心',settings:'下载设置'};
const states={running:'下载中',queued:'等待中',paused:'已暂停',failed:'需要处理',done:'已完成',external:'外部任务'};
let page='files', account=null, path='/', rows=[], jobs=[], prefs={}, chosen=new Set(), quick=false;
let busy=false, login='正在连接夸克网盘…', filter='all', sortKey='name', direction=1, query='', adding=false;
const content=$('#content');
let timer;
function notify(s){
 const el=$('.toast'); el.textContent=s; el.hidden=false;
 clearTimeout(timer); timer=setTimeout(()=>el.hidden=true,3400);
}
function confirmChoice(title,desc,fn){
 const d=$('#confirm'); $('dialog h3').textContent=title; $('dialog p').textContent=desc;
 $('#cancel').onclick=()=>d.close(); $('#accept').onclick=()=>{d.close();fn()}; d.showModal();
}
function fileIcon(name,folder=false){
 if(folder) return '<span class="fileicon folder"><svg viewBox="0 0 32 28"><path fill="#ffbc4d" d="M1 6Q1 3 4 3h8l3 3h13q3 0 3 3v13q0 3-3 3H4q-3 0-3-3Z"/><rect x="3" y="8" width="26" height="10" rx="2" fill="#fff6dd"/><path d="M1 10h30v12q0 3-3 3H4q-3 0-3-3Z" fill="#ffd577"/></svg></span>';
 const kind=/\.(zip|7z|rar|tar|gz|00\d)$/i.test(name)?'archive':/\.(mp4|mov|mkv)$/i.test(name)?'video':/\.(png|webp|gif|jpg|jpeg)$/i.test(name)?'photo':'file';
 return `<span class="fileicon ${kind}">${svg(kind)}</span>`;
}
function button(action,icon,label='',title=label,extra=''){
 return `<button data-act="${action}" class="${label?'':'square'} ${extra}" title="${esc(title)}">${icon?svg(icon):''}${esc(label)}</button>`;
}
function go(p){
 page=p; query=$('#search').value=''; content.scrollTop=0; render();
}
function list(p){if(account&&!busy)post('list',{path:p})}
function sidebar(){
 const active=jobs.filter(j=>['running','queued','external'].includes(j.status)).length;
 const speed=jobs.reduce((a,j)=>a+j.speed,0);
 $('#nav').innerHTML=Object.keys(names).map(p=>`<button data-act="${p}" class="${p===page?'active':''}">${svg(p)}${names[p]}${p==='transfers'&&active?'<span class="badge">'+active+'</span>':''}</button>`).join('');
 $('#quick').innerHTML=quick?'<div class="eyebrow">快捷访问</div>'+button('share','files','来自：分享'):'';
 $('#speed').innerHTML=active?`<button data-act="transfers">${svg('download')}${size(speed)}/s<small>${active} 项</small></button>`:'';
 $('#account').innerHTML=account?`<small>已用 ${size(account.used)} / ${size(account.total)}</small>
 ${progress(account.used*100/(account.total||1))}<div class="person"><span class="avatar">${esc(Array.from(account.name)[0])}</span>
 <div class="grow"><b class="truncate">${esc(account.name)}</b><small>${account.member==='SUPER_VIP'?'超级会员':'夸克网盘'}</small></div>${button('logout','logout','','退出账号')}</div>`:
 button('login','cloud','登录夸克网盘');
}
function header(){
 $('#back').disabled=!account||page!=='files'||path==='/';
 $('#refresh').disabled=busy||page!=='files'||!account;
 $('#search').disabled=page==='settings'||!account;
 $('#search').placeholder=page==='transfers'?'搜索传输任务':'搜索当前目录';
 const a=$('#action');
 a.disabled=!!account&&page==='files'&&(!chosen.size||adding||busy);
 a.innerHTML=!account?svg('cloud')+'网页登录':page==='files'?svg('download')+(adding?'添加中…':chosen.size?'下载 ('+chosen.size+')':'下载所选'):svg('files')+'浏览文件';
}
function heading(title,sub,right=''){
 return `<div class="title"><div class="grow"><h1>${title}</h1>${sub}</div>${right}</div>`;
}
function render(){
 sidebar();header();
 if(!account && page!=='settings'){
  content.innerHTML=`<div class="empty"><img src="icon.svg"><h1>轻舟</h1><p>${esc(login||'登录后浏览夸克网盘，管理本地下载')}</p>${button('login','cloud','使用夸克网页登录','','primary')}</div>`;
 }else if(page==='settings')settings();else if(page==='files')files();else transfers();
}
const contains=name=>name.toLowerCase().includes(query.toLowerCase());
function files(){
 const parts=path.split('/').filter(Boolean);
 const crumbs=['全部文件',...parts].map((s,i)=>`<button data-level="${i}"><span class="truncate">${esc(s)}</span></button>`).join(svg('right'));
 const visible=rows.filter(r=>contains(r.name)).sort((a,b)=>Number(b.folder)-Number(a.folder)||direction*(sortKey==='name'?a.name.localeCompare(b.name,'zh-CN',{numeric:true}):a[sortKey]-b[sortKey]));
 const all=visible.length&&visible.every(r=>chosen.has(r.fid));
 const col=(k,label)=>`<button data-sort="${k}">${label}${sortKey===k?svg(direction===1?'up':'download'):''}</button>`;
 const body=visible.map(r=>{
  const on=chosen.has(r.fid);
  return `<tr data-id="${esc(r.fid)}" class="${on?'checked':''}">
  <td><input type="checkbox" aria-label="选择文件" ${on?'checked':''}></td>
  <td><button class="file" data-act="item" title="${esc(r.name)}">${fileIcon(r.name,r.folder)}<span class="truncate">${esc(r.name)}</span></button></td>
  <td>${r.folder?'—':size(r.size)}</td>
  <td>${r.time?new Date(r.time*(r.time>1e12?1:1000)).toLocaleDateString('zh-CN'):'—'}</td>
  <td>${button('one','download','','下载此项')}</td></tr>`;
 }).join('');
 content.innerHTML=heading(esc(parts.at(-1)||'全部文件'),`<div class="crumb">${crumbs}</div>`,
 chosen.size?button('clear',null,'取消选择'):'<span class="sub">'+visible.length+' 项</span>')+
 (busy?'<div class="empty"><p>正在读取文件…</p></div>':!visible.length?`<div class="empty">${svg('files')}<h2>${query?'未找到匹配的文件':'文件夹为空'}</h2></div>`:
 `<table class="table"><colgroup><col width="43"><col><col width="110"><col width="118"><col width="51"></colgroup>
 <thead><tr><th><input id="all" type="checkbox" aria-label="全选" ${all?'checked':''}></th><th>${col('name','文件名')}</th><th>${col('size','大小')}</th><th>${col('time','修改日期')}</th><th></th></tr></thead><tbody>${body}</tbody></table>
 <div class="foot">共 ${visible.length} 项 · 已选 ${chosen.size} 项</div>`);
 if($('#all'))$('#all').onclick=e=>{for(const r of visible)e.target.checked?chosen.add(r.fid):chosen.delete(r.fid);header();files()};
}
function transfers(){
 const filters={all:'全部',active:'进行中',paused:'已暂停',failed:'需要处理',done:'已完成'};
 const match=(j,k)=>k==='all'||(k==='active'?['queued','external','running'].includes(j.status):j.status===k);
 const visible=jobs.filter(j=>contains(j.name)&&match(j,filter));
 const own=jobs.filter(j=>!j.external);
 const buttons=(own.some(j=>match(j,'active'))?button('pauseAll','pause','全部暂停','','pill'):'')+
 (own.some(j=>['paused','failed'].includes(j.status))?button('resumeAll','play','全部继续','','pill'):'');
 const controls=Object.entries(filters).map(([k,label])=>`<button class="${k===filter?'selected':''}" data-filter="${k}">${label} <b>${jobs.filter(j=>match(j,k)).length}</b></button>`).join('');
 const rows=visible.slice(0,300).map(j=>{
  const pct=j.status==='done'?100:j.size?100*j.got/j.size:0;
  const desc=j.external?'外部任务 · '+j.count+' / '+j.total+' 个文件':j.path;
  const action=j.external?'':match(j,'active')?button('pause',null,'暂停','','pale'):
   (j.status==='done'?'':button('resume',null,j.status==='failed'?'重试':'继续','','pale'))+button('remove','close','','移除记录');
  return `<section class="transfer ${j.status}" data-id="${esc(j.id)}" data-path="${esc(j.external?j.path:'')}">${fileIcon(j.name,j.external)}
    <div class="grow"><div class="row"><b class="grow truncate" title="${esc(j.name)}">${esc(j.name)}</b><span class="status">${states[j.status]}</span>
    <div class="actions">${action}${button('reveal','files','','打开所在目录')}</div></div>
    <small class="truncate" title="${esc(j.path)}">${esc(desc)}</small>
    ${j.error?'<small class="warn">'+esc(j.error)+'</small>':''}
    <div class="info">${progress(pct)}<b>${pct===100?'100':pct.toFixed(2)}%</b><span>${size(j.got)} / ${size(j.size)}</span>
    ${j.speed?'<span>'+size(j.speed)+'/s</span>':''}${j.lanes?'<span>'+j.lanes+' 路</span>':''}</div></div></section>`;
 }).join('');
 const count=jobs.length;
 content.innerHTML=heading('传输中心','<p>下载到电脑 · '+esc(prefs.folder)+'</p>',`<div class="actions">${buttons}${button('open','files','下载目录','','pill')}</div>`)+
 `<div class="filters">${controls}</div>`+(count?`<div class="summary"><span class="live">实时更新</span><span>总速度 ${size(jobs.reduce((a,j)=>a+j.speed,0))}/s</span></div>`:'')+
 (rows||`<div class="empty">${svg('transfers')}<h2>暂无匹配的任务</h2>${button('files','files','浏览文件','','pale')}</div>`)+
 (visible.length>300?'<p class="sub">显示前 300 项，可通过搜索缩小范围</p>':'');
}
function settings(){
 const setting=(label,desc,control)=>`<div class="setting"><div class="grow"><h3>${label}</h3><p>${esc(desc)}</p></div>${control}</div>`;
 const num=(id,max)=>`<input aria-label="${id}" id="${id}" type="number" min="1" max="${max}" value="${prefs[id]}">`;
 content.innerHTML=heading('下载设置','<p>根据网络状况调整并发参数</p>')+
 '<div class="card">'+setting('默认下载目录',prefs.folder,button('choose','files','更改','','pill'))+'</div><h2>传输性能</h2><div class="card">'+
 setting('同时下载文件数','可选 1–16 个。文件较多时可适当提高。',num('files',16))+
 setting('单个文件最大并发','可选 1–32 路。全部任务共享 32 路连接。',num('lanes',32))+
 setting('分段大小','只影响新加入的文件。已有任务保留原来的断点布局。',
 '<select id="block">'+[1,2,4,8,16,32].map(v=>`<option value="${v}" ${v===prefs.block?'selected':''}>${v} MiB</option>`).join('')+'</select>')+
 '</div><div class="row">'+button('save',null,'保存设置','','primary')+button('defaults',null,'恢复推荐参数')+'</div><p class="foot">退出应用后下载停止，下次打开自动恢复。外部任务独立运行，不受这些设置影响。</p>';
}

function download(ids){
 if(!ids.length||adding)return;
 adding=true;header();post('download',{ids});notify('正在添加下载任务…');
}
window.receive=(topic,data)=>{
 switch(topic){
 case 'settings':prefs=data;if(page==='settings')settings();return;
 case 'profile':account=data;go('files');return;
 case 'busy':busy=true;break;
 case 'listing':
  if(data.path!==path){query=$('#search').value='';content.scrollTop=0}
  path=data.path;rows=data.rows;chosen.clear();busy=false;
  if(path==='/')quick=rows.some(r=>r.name==='来自：分享'&&r.folder);
  break;
 case 'jobs':jobs=data;sidebar();if(page==='transfers')transfers();return;
 case 'loggedOut':account=null;login=data||'';jobs=[];busy=quick=adding=false;chosen.clear();rows=[];path='/';go('files');return;
 case 'added':adding=false;chosen.clear();notify(data);filter='all';go('transfers');return;
 case 'error':busy=false;adding=false;notify(data);break;
 case 'notice':notify(data);return;
 }
 render();
};
$('#back').innerHTML=svg('back');$('#refresh').innerHTML=svg('refresh');$('#open').innerHTML=svg('files');$('#glass').innerHTML=svg('search');
$('#back').onclick=()=>list(path.slice(0,path.lastIndexOf('/'))||'/');
$('#refresh').onclick=()=>list(path);
$('#open').onclick=()=>post('open');
$('#action').onclick=()=>!account?post('login'):page==='files'?download([...chosen]):go('files');
$('#search').oninput=e=>{query=e.target.value;content.scrollTop=0;page==='files'?files():transfers()};
document.onkeydown=e=>{if(e.ctrlKey&&e.key.toLowerCase()==='k'){e.preventDefault();$('#search').focus()}};
document.addEventListener('click',e=>{
 const btn=e.target.closest('button'), tr=e.target.closest('tr[data-id]'), card=e.target.closest('.transfer');
 if(!btn&&!tr)return;
 const action=btn?.dataset.act, id=tr?.dataset.id||card?.dataset.id;
 if(btn?.dataset.level!==undefined){list('/'+path.split('/').filter(Boolean).slice(0,+btn.dataset.level).join('/'));return}
 if(btn?.dataset.sort){
   const key=btn.dataset.sort;
   direction=sortKey===key?-direction:1;sortKey=key;files();return;
 }
 if(btn?.dataset.filter){filter=btn.dataset.filter;transfers();return}
 if(tr){
   const r=rows.find(row=>row.fid===id);
   if(action==='one'){download([id]);return}
   if(action==='item'&&r.folder){list((path==='/'?'':path)+'/'+r.name);return}
   if(chosen.has(id))chosen.delete(id);else chosen.add(id);header();files();return;
 }
 if(Object.hasOwn(names,action)){go(action);return}
 switch(action){
 case 'login':case 'open':case 'choose':post(action);break;
 case 'logout':confirmChoice('退出当前账号？','应用内下载将停止，已保存的进度会保留。独立运行的 kuake 不受影响。',()=>post('logout'));break;
 case 'share':go('files');list('/来自：分享');break;
 case 'clear':chosen.clear();header();files();break;
 case 'pause':case 'resume':post(action,{id});break;
 case 'pauseAll':case 'resumeAll':post(action.replace('All',''),{id:'*'});break;
 case 'remove':confirmChoice('移除下载记录？','未完成的临时文件将被清除，已下载完成的文件会保留。',()=>post('remove',{id}));break;
 case 'reveal':post('open',card.dataset.path?{external:card.dataset.path}:{id});break;
 case 'save':post('save',{files:$('#files').value,lanes:$('#lanes').value,block:$('#block').value});break;
 case 'defaults':$('#files').value=4;$('#lanes').value=8;$('#block').value=8;break;
 }
});
render();
post('ready');
