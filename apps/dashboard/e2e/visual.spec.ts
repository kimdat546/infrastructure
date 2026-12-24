import {test,expect} from '@playwright/test';
test('demo layout in both system themes and phone width', async({page})=>{
 for(const theme of ['light','dark'] as const){
  await page.emulateMedia({colorScheme:theme,reducedMotion:'reduce'});
  for(const width of [1280,390]){
   await page.setViewportSize({width,height:900});
   for(const path of ['/','/machines/mac/','/machines/thinkpad-e480/','/machines/vps/']){
    await page.goto(path);await expect(page.getByRole('heading',{level:1})).toBeVisible();
    expect(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth)).toBe(true);
   }
  }
 }
});

test('Retro Tactile design and semantic text contrast remain stable on both schemes',async({page})=>{
 const tokens={
  light:{canvas:'#E2E4D8',surface:'#F7F6EE',border:'#77796B',text:'#242720',muted:'#505449',primary:'#EBA332',focus:'#235BA7',edge:'#676957',good:'#28623E',warn:'#79501A'},
  dark:{canvas:'#1D201D',surface:'#292C27',border:'#858A7D',text:'#EAEADE',muted:'#BFC5B6',primary:'#EBA332',focus:'#82A9ED',edge:'#838678',good:'#91C99E',warn:'#EEB66B'}
 };
 for(const scheme of ['light','dark'] as const){
  await page.emulateMedia({colorScheme:scheme}); await page.goto('/');
  await expect(page.locator('html')).toHaveAttribute('data-theme',scheme);
  const palette=await page.evaluate(()=>{
   const css=getComputedStyle(document.documentElement);
   return Object.fromEntries(['canvas','surface','border','text','muted','primary','focus','edge','good','warn','danger'].map(k=>[k,css.getPropertyValue('--'+k).trim().toUpperCase()]));
  });
  expect(palette).toMatchObject(tokens[scheme]);
  await expect(page.getByRole('heading',{name:'Mọi thứ ổn'})).toBeVisible();
  const rgb=(hex:string)=>'rgb('+[1,3,5].map(i=>parseInt(hex.slice(i,i+2),16)).join(', ')+')';
  await expect(page.locator('.hero')).toHaveCSS('background-color',rgb(palette.surface));
  await expect(page.locator('.hero')).toHaveCSS('border-radius','6px');
  expect(await page.locator('.hero').evaluate(e=>getComputedStyle(e).boxShadow)).toMatch(/0px 3px 0px/);
  await expect(page.locator('.brand-mark')).toHaveCSS('background-color',rgb(palette.primary));
  for(const meta of await page.locator('meta[name="theme-color"]').all())await expect(meta).toHaveAttribute('content',palette.surface);
  const progressRules=await page.evaluate(()=>Array.from(document.styleSheets).flatMap(s=>Array.from(s.cssRules)).filter(r=>r instanceof CSSStyleRule&&r.selectorText==='progress::-webkit-progress-value').map(r=>(r as CSSStyleRule).style.background));
  expect(progressRules).toContain('var(--focus)');
  await page.getByRole('link',{name:'Mac',exact:true}).click();
  await expect(page.locator('.curve').first()).toHaveCSS('stroke',rgb(palette.focus));
  const luminance=(s:string)=>[1,3,5].map(i=>parseInt(s.slice(i,i+2),16)/255).map(v=>v<=.04045?v/12.92:((v+.055)/1.055)**2.4).reduce((a,v,i)=>a+v*[.2126,.7152,.0722][i],0);
  const ratio=(a:string,b:string)=>{const x=luminance(a),y=luminance(b);return (Math.max(x,y)+.05)/(Math.min(x,y)+.05);};
  const checks=['text','muted','focus','good','warn','danger'].flatMap(k=>['canvas','surface'].map(bg=>ratio(palette[k],palette[bg])));
  checks.push(ratio('#242720',palette.primary));
  expect(Math.min(...checks)).toBeGreaterThanOrEqual(4.5);
  console.log('RETRO AA',scheme,Math.min(...checks).toFixed(2));
 }
});
