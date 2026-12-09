// 副作用模块：浏览器入口、实验页、测试都先 import 它。
import { setPlatform } from "./index";
import { webPlatform } from "./web";

setPlatform(webPlatform);
