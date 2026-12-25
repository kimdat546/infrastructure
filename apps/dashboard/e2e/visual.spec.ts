import {test,expect} from '@playwright/test';
test('demo layout in both system themes and phone width', async({page})=>{
 for(const theme of ['light','dark'] as const){
  await page.emulateMedia({colorScheme:theme,reducedMotion:'reduce'});
  for(const width of [390,768,1000,1280]){
   await page.setViewportSize({width,height:900});
   for(const path of ['/','/machines/mac/','/machines/thinkpad-e480/','/machines/vps/']){
    await page.goto(path);await expect(page.getByRole('heading',{level:1})).toBeVisible();
    if(path==='/'){
      const machines=await page.locator('.cards').boundingBox(),services=await page.locator('.services').boundingBox();
      expect(machines&&services).toBeTruthy();
      if(width>=1000){
        expect(Math.abs(machines!.y-services!.y)).toBeLessThan(2);
        expect(Math.abs(machines!.height-services!.height)).toBeLessThan(2);
        expect(services!.x).toBeGreaterThan(machines!.x+machines!.width);
      }else expect(services!.y).toBeGreaterThan(machines!.y+machines!.height);
    }
    expect(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth)).toBe(true);
   }
  }
 }
});

test('Retro Tactile design and semantic text contrast remain stable on both schemes',async({page})=>{
 const tokens={
  light:{meter:'#776956',canvas:'#ECE6D8',surface:'#FBF7EE',border:'#B9AB96',text:'#2C2722',muted:'#60564B',primary:'#EBA332',focus:'#235BA7',edge:'#826F59',good:'#28623E',warn:'#79501A'},
  dark:{meter:'#BAA992',canvas:'#25211F',surface:'#302B27',border:'#655950',text:'#F1E8D9',muted:'#C9BCAC',primary:'#EBA332',focus:'#82A9ED',edge:'#9E8870',good:'#91C99E',warn:'#EEB66B'}
 };
 for(const scheme of ['light','dark'] as const){
  await page.emulateMedia({colorScheme:scheme}); await page.goto('/');
  await expect(page.locator('html')).toHaveAttribute('data-theme',scheme);
  const palette=await page.evaluate(()=>{
   const css=getComputedStyle(document.documentElement);
   return Object.fromEntries(['meter','canvas','surface','border','text','muted','primary','focus','edge','good','warn','danger'].map(k=>[k,css.getPropertyValue('--'+k).trim().toUpperCase()]));
  });
  expect(palette).toMatchObject(tokens[scheme]);
  await expect(page.getByRole('heading',{name:'Mọi thứ ổn'})).toBeVisible();
  const rgb=(hex:string)=>'rgb('+[1,3,5].map(i=>parseInt(hex.slice(i,i+2),16)).join(', ')+')';
  await expect(page.locator('.hero')).toHaveCSS('border-top-width','0px');
  for(const sel of ['.hero','.services'])await expect(page.locator(sel)).toHaveCSS('box-shadow','none');
  expect(await page.locator('.machine').first().evaluate(e=>getComputedStyle(e).boxShadow)).toMatch(/0px 3px 0px/);
  for(const sel of ['.stretch','.service a','.theme'])await expect(page.locator(sel).first()).toHaveCSS('color',rgb(palette.text));
  await expect(page.locator('.brand-mark')).toHaveCSS('background-color',rgb(palette.primary));
  for(const meta of await page.locator('meta[name="theme-color"]').all())await expect(meta).toHaveAttribute('content',palette.surface);
  const progressRules=await page.evaluate(()=>Array.from(document.styleSheets).flatMap(s=>Array.from(s.cssRules)).filter(r=>r instanceof CSSStyleRule&&r.selectorText==='progress::-webkit-progress-value').map(r=>(r as CSSStyleRule).style.background));
  expect(progressRules).toContain('var(--meter)');
  await page.getByRole('link',{name:'Mac',exact:true}).click();
  await expect(page.locator('.curve').first()).toHaveCSS('stroke',rgb(palette.focus));
  const luminance=(s:string)=>[1,3,5].map(i=>parseInt(s.slice(i,i+2),16)/255).map(v=>v<=.04045?v/12.92:((v+.055)/1.055)**2.4).reduce((a,v,i)=>a+v*[.2126,.7152,.0722][i],0);
  const ratio=(a:string,b:string)=>{const x=luminance(a),y=luminance(b);return (Math.max(x,y)+.05)/(Math.min(x,y)+.05);};
  const checks=['text','muted','focus','good','warn','danger'].flatMap(k=>['canvas','surface'].map(bg=>ratio(palette[k],palette[bg])));
  checks.push(ratio('#2C2722',palette.primary));
  expect(Math.min(...checks)).toBeGreaterThanOrEqual(4.5);
  console.log('RETRO AA',scheme,Math.min(...checks).toFixed(2));
 }
});
