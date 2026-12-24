import {test,expect} from '@playwright/test';
test('desktop demo has one overview, theme toggle and keyboard navigation',async({page})=>{
 await page.goto('/');
 await expect(page.getByRole('heading',{level:1})).toBeVisible();
 await expect(page.getByRole('navigation')).toHaveCount(0);
 await expect(page.getByText('Infrastructure',{exact:true}).first()).toBeVisible();
 const theme=page.getByRole('button',{name:/Chuyển sang giao diện/});
 await theme.focus(); await page.keyboard.press('Enter');
 const selected=await page.locator('html').getAttribute('data-theme');
 await page.reload();await expect(page.locator('html')).toHaveAttribute('data-theme',selected!);
 await page.getByRole('link',{name:/Mac/}).focus();await page.keyboard.press('Enter');
 await expect(page).toHaveURL(/machines\/mac\/$/);await expect(page.getByRole('heading',{level:1,name:'Mac'})).toBeVisible();
 await page.getByRole('link',{name:'Về tổng quan'}).click();
 await expect(page).toHaveURL(/\/$/);
});
test.use({viewport:{width:390,height:844},hasTouch:true,isMobile:true});
test('phone: touch machine and return without horizontal overflow', async({page})=>{
 await page.goto('/');
 expect(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth)).toBe(true);
 await page.getByRole('link',{name:/ThinkPad/}).tap();
 await expect(page.getByRole('heading',{level:1,name:'ThinkPad E480',exact:true})).toBeVisible();
 expect(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth)).toBe(true);
 await page.getByRole('link',{name:'Về tổng quan'}).tap();
});
