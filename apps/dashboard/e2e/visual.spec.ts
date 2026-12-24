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
