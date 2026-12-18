// The release entry has no synthetic billing or provider input.
import assets from './assets.js';
import {readApi,supplemental} from './worker-data';
import {createDashboardWorker} from './worker-http';

export default createDashboardWorker({readApi,supplemental,assets});
