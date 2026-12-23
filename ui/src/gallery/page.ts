// The page of a saved card gallery: one HTML file with everything but the
// card pictures inside, so it works from a folder, a USB stick or any web
// host, without an internet connection.

export interface GalleryCard {
  name: string;
  image: string;
  back?: { name: string; image: string };
  type: string;
  elements?: string[];
  rarity?: string;
  set?: string;
  artist?: string;
  /** What the card says, as label and value. */
  facts?: [string, string][];
  /** Width divided by height, and corner rounding as a share of the width. */
  ratio: number;
  corner: number;
}

export interface GalleryPage {
  title: string;
  intro: string;
  cards: GalleryCard[];
}

const escapeHtml = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
/** JSON that cannot end the script it stands in. */
const inlineJson = (v: unknown) => JSON.stringify(v).replace(/</g, "\\u003c").replace(/\u2028/g, "\\u2028").replace(/\u2029/g, "\\u2029");

export function galleryHtml(p: GalleryPage): string {
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src 'self' data: file:; style-src 'unsafe-inline'; script-src 'unsafe-inline'">
<title>${escapeHtml(p.title)}</title>
<style>${CSS}</style>
</head>
<body>
<header>
<h1>${escapeHtml(p.title)}</h1>
${p.intro
  .split(/\n+/)
  .filter((x) => x.trim())
  .map((x) => `<p>${escapeHtml(x.trim())}</p>`)
  .join("\n")}
<form id="find" role="search">
<input id="q" type="search" placeholder="Search names and text" aria-label="Search cards">
<span id="filters"></span>
<select id="sort" aria-label="Sort"><option value="">In order</option><option value="name">By name</option></select>
</form>
<p id="count" role="status"></p>
</header>
<main id="cards"></main>
<noscript><p>Turn on JavaScript to see the cards.</p></noscript>
<dialog id="one" aria-labelledby="one-name">
<button id="close" type="button" aria-label="Close">&#10005;</button>
<div id="one-pictures"></div>
<div id="one-text"><h2 id="one-name"></h2><dl id="one-facts"></dl><p id="one-artist"></p>
<nav><button id="prev" type="button">&#8592; Previous</button> <button id="next" type="button">Next &#8594;</button></nav></div>
</dialog>
<script id="data" type="application/json">${inlineJson(p.cards)}</script>
<script>${SCRIPT}</script>
</body>
</html>
`;
}

const CSS = `
:root{color-scheme:light dark;--bg:#f5f3ee;--fg:#1d1a16;--soft:#6b6459;--line:#d8d2c6;--panel:#fff}
@media(prefers-color-scheme:dark){:root{--bg:#17151b;--fg:#efebe4;--soft:#a79f94;--line:#3a3642;--panel:#221f29}}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--fg);font:16px/1.5 system-ui,"Segoe UI",sans-serif}
header{max-width:1400px;margin:0 auto;padding:32px 20px 8px}
h1{margin:0 0 4px;font-size:clamp(26px,4vw,40px);line-height:1.15;overflow-wrap:anywhere}
header p{margin:6px 0;max-width:70ch}
form{display:flex;flex-wrap:wrap;gap:8px;margin:20px 0 8px}
#filters{display:contents}
input,select,button{font:inherit;color:inherit;background:var(--panel);border:1px solid var(--line);border-radius:8px;padding:8px 12px}
input{flex:1 1 240px;min-width:0}
select{max-width:100%}
button{cursor:pointer}
:focus-visible{outline:3px solid #7a5cff;outline-offset:2px}
#count{color:var(--soft);font-size:14px}
main{max-width:1400px;margin:0 auto;padding:8px 20px 60px;display:grid;grid-template-columns:repeat(auto-fill,minmax(min(200px,42vw),1fr));gap:18px;align-items:center}
main a{display:block;color:inherit;transition:transform .15s}
main a:hover{transform:translateY(-4px)}
.card{display:block;width:100%;box-shadow:0 3px 12px rgb(0 0 0/.28);background:var(--line);overflow:hidden}
.card img{display:block;width:100%;height:100%}
@media(prefers-reduced-motion:reduce){main a{transition:none}main a:hover{transform:none}}
dialog{width:min(980px,96vw);max-height:94vh;padding:24px;border:1px solid var(--line);border-radius:14px;background:var(--bg);color:var(--fg);overflow:auto}
dialog::backdrop{background:rgb(0 0 0/.65)}
dialog[open]{display:flex;flex-wrap:wrap;gap:24px}
#one-pictures{display:flex;flex-wrap:wrap;gap:14px;flex:1 1 320px;justify-content:center;align-items:flex-start}
#one-pictures .card{width:min(360px,100%)}
#one-pictures.two .card{width:min(260px,100%)}
#one-text{flex:1 1 260px;min-width:0}
h2{margin:0 44px 12px 0;line-height:1.2;overflow-wrap:anywhere}
dt{color:var(--soft);font-size:13px;margin-top:10px}
dd{margin:0;white-space:pre-line;overflow-wrap:anywhere}
#one-artist{color:var(--soft)}
#close{position:absolute;right:16px;top:16px;z-index:1}
nav{margin-top:20px}
`;

// Plain script, so the page needs nothing else. Text only ever goes in as text.
const SCRIPT = `
(function(){
var all=JSON.parse(document.getElementById("data").textContent),$=function(id){return document.getElementById(id)};
var plain=function(s){return String(s).normalize("NFKD").replace(/[\\u0300-\\u036f]/g,"").toLowerCase()};
var used={};
all.forEach(function(c,i){
  var k=plain(c.name).replace(/[^a-z0-9]+/g,"-").replace(/^-|-$/g,"")||"card";
  var id=k;for(var n=2;used[id]!==undefined;n++)id=k+"-"+n;
  used[id]=i;c.id=id;
  c.words=plain([c.name,c.back?c.back.name:"",c.type,c.rarity||"",c.set||"",c.artist||""].concat(c.elements||[],(c.facts||[]).map(function(f){return f[1]})).join(" "));
});
function node(tag,text,cls){var e=document.createElement(tag);if(text!==undefined)e.textContent=text;if(cls)e.className=cls;return e}
function face(c,image,name,lazy){
  var box=node("span",undefined,"card");
  box.style.aspectRatio=c.ratio;box.style.borderRadius=(c.corner*100)+"% / "+(c.corner*c.ratio*100)+"%";
  var img=node("img");img.alt=name;if(lazy)img.loading="lazy";img.src=image;box.appendChild(img);return box}
var filters=[["type","Type"],["elements","Element"],["rarity","Rarity"],["set","Set"]].map(function(f){
  var seen=[];all.forEach(function(c){[].concat(c[f[0]]||[]).forEach(function(v){if(v&&seen.indexOf(v)<0)seen.push(v)})});
  if(seen.length<2)return null;
  var s=node("select");s.setAttribute("aria-label",f[1]);
  var first=node("option",f[1]+": all");first.value="";s.appendChild(first);
  seen.forEach(function(v){var o=node("option",v);o.value=v;s.appendChild(o)});
  s.addEventListener("change",draw);$("filters").appendChild(s);return{key:f[0],el:s};
}).filter(Boolean);
var shown=[];
function draw(){
  var words=plain($("q").value).split(/\\s+/).filter(Boolean);
  shown=all.filter(function(c){
    return words.every(function(w){return c.words.indexOf(w)>=0})&&filters.every(function(f){return!f.el.value||[].concat(c[f.key]||[]).indexOf(f.el.value)>=0});
  });
  if($("sort").value==="name")shown=shown.slice().sort(function(a,b){return a.name.localeCompare(b.name)});
  var list=document.createDocumentFragment();
  shown.forEach(function(c){var a=node("a");a.href="#"+c.id;a.appendChild(face(c,c.image,c.name,true));list.appendChild(a)});
  $("cards").replaceChildren(list);
  $("count").textContent=shown.length===all.length?all.length+(all.length===1?" card":" cards"):shown.length+" of "+all.length+" cards";
}
var dialog=$("one"),current=null;
function open(){
  var i=used[decodeURIComponent(location.hash.slice(1))],c=i===undefined?null:all[i];
  current=c;
  if(!c){if(dialog.open)dialog.close();return}
  $("one-name").textContent=c.back&&c.back.name!==c.name?c.name+" / "+c.back.name:c.name;
  var pics=[face(c,c.image,c.name)];if(c.back)pics.push(face(c,c.back.image,c.back.name+" (back)"));
  $("one-pictures").className=c.back?"two":"";$("one-pictures").replaceChildren.apply($("one-pictures"),pics);
  var facts=[];(c.facts||[]).forEach(function(f){facts.push(node("dt",f[0]),node("dd",f[1]))});
  $("one-facts").replaceChildren.apply($("one-facts"),facts);
  $("one-artist").textContent=c.artist?"Art: "+c.artist:"";
  var at=shown.indexOf(c);$("prev").disabled=at<=0;$("next").disabled=at<0||at>=shown.length-1;
  if(!dialog.open)dialog.showModal();
}
function step(by){var c=shown[shown.indexOf(current)+by];if(c)location.replace("#"+c.id)}
$("prev").addEventListener("click",function(){step(-1)});
$("next").addEventListener("click",function(){step(1)});
$("close").addEventListener("click",function(){dialog.close()});
dialog.addEventListener("click",function(e){if(e.target===dialog)dialog.close()});
dialog.addEventListener("keydown",function(e){if(e.key==="ArrowLeft")step(-1);if(e.key==="ArrowRight")step(1)});
dialog.addEventListener("close",function(){if(current){history.replaceState(null,"",location.pathname+location.search);current=null}});
window.addEventListener("hashchange",open);
$("q").addEventListener("input",draw);$("sort").addEventListener("change",draw);
$("find").addEventListener("submit",function(e){e.preventDefault()});
draw();open();
})();
`;
