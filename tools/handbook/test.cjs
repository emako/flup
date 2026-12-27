// npm test after npm run build. All checks run on the local artifact, offline.
const {chromium}=require('playwright-core');
const assert=require('node:assert/strict');
const path=require('node:path');
const {pathToFileURL}=require('node:url');
const {locales}=require('./editions.cjs');
const file=pathToFileURL(path.resolve(__dirname,'../../index.html')).href;

async function test(){
  const browser=await chromium.launch(process.env.CHROME_PATH?{executablePath:process.env.CHROME_PATH}:{channel:'chrome'});
  try {
    const page=await browser.newPage();
    page.setDefaultTimeout(5000);
    const errors=[];
    page.on('pageerror',e=>errors.push(e.message));
    page.on('request',r=>{if(/^https?:/.test(r.url()))errors.push(r.url())});
    await page.context().setOffline(true);
    await page.goto(file+'#c7');
    await page.selectOption('#scene','tab');
    await page.selectOption('#dpi','150');
    for(const lang of ['en','ja','zh-TW','zh-CN']){
      await page.selectOption('#lang',lang);
      await page.waitForFunction(l=>document.documentElement.lang===l && document.querySelector('#c7:not([hidden])'),lang);
      assert.equal(await page.inputValue('#dpi'),'150');
      assert.equal(await page.inputValue('#scene'),'tab');
    }
    let canonical;
    for(const lang of Object.keys(locales)){
      await page.setViewportSize({width:1440,height:900});
      await page.goto(file+'?lang='+lang+'#home');
      const result=await page.evaluate(()=>{
        const ids=[...document.querySelectorAll('[id]')].map(n=>n.id);
        const missing=[...document.querySelectorAll('[href^="#"]')].filter(a=>!ids.includes(a.getAttribute('href').slice(1)));
        return {
          locale:document.documentElement.lang,
          duplicates:ids.filter((id,i)=>ids.indexOf(id)!==i),missing:missing.map(a=>a.outerHTML),
          signatures:[...document.querySelectorAll('.doc article')].map(a=>[
            [...a.querySelectorAll('h1,h2,h3,h4')].map(h=>h.id),a.querySelectorAll('figure > svg').length,
            [...a.querySelectorAll('a.ref')].map(a=>a.href).sort(),a.querySelectorAll('table').length])
        };
      });
      assert.equal(result.locale,lang);
      assert.deepEqual(result.duplicates,[]);
      assert.deepEqual(result.missing,[]);
      assert.equal(result.signatures.length,8);
      canonical??=result.signatures;
      assert.deepEqual(result.signatures,canonical);
      await page.click('.stats a[href="#c7"]');
      await page.waitForSelector('#nativeFrame');
      for(const scale of ['100','150']){
        await page.selectOption('#dpi',scale);
        for(const state of ['idle','tab','hover','press','progress','busy']){
          await page.selectOption('#scene',state);
          const ok=await page.evaluate(async()=>{
            const img=document.querySelector('#nativeFrame');
            await img.decode();
            return img.naturalWidth>0 && document.querySelector('#a11y').textContent.includes('Button');
          });
          assert(ok);
        }
      }
      await page.keyboard.press('Control+k');
      await page.fill('#query','DX11');
      await page.keyboard.press('Enter');
      await page.waitForSelector('#dialogDemo');
      await page.selectOption('#render','device');
      assert.match(await page.innerText('#routing'),/TaskDialogIndirect/);
      await page.selectOption('#render','cpu');
      assert.match(await page.innerText('#routing'),/Direct2D/);
      await page.click('#back');
      for(let i=0;i<2;i++){
        await page.locator('#modes button').nth(i).click();
        for(let j=0;j<6;j++){
          await page.locator('#steps button').nth(j).click();
          assert(await page.evaluate(()=>!!document.querySelector(document.querySelector('#learn').hash)));
        }
      }
      for(const width of [1440,1024,768,390,320]){
        await page.setViewportSize({width,height:800});
        const bad=await page.evaluate(()=>{
          const result=[];
          for(const id of ['home','lab','c1','c2','c3','c4','c5','c6','c7','c8']){
            history.replaceState(null,'','#'+id);
            window.dispatchEvent(new HashChangeEvent('hashchange'));
            if(document.documentElement.scrollWidth>innerWidth)result.push(id);
          }
          return result;
        });
        assert.deepEqual(bad,[],lang+' width '+width+': '+bad.join(', '));
      }
      console.log(lang,'OK');
    }
    assert.deepEqual(errors,[]);
  } finally {await browser.close()}
}
test().catch(e=>{console.error(e);process.exitCode=1});
