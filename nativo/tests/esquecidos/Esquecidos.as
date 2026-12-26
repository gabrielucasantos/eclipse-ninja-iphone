// Imita, com os mesmos nomes, as partes do jogo que guardam arquivos e contam quem os usa.
// Para refazer o esquecidos.abc: veja src/esquecidos.rs.
package com.tencent.morefun.framework.net.data {
    public class LoadTaskAssetInfo {
        private var _referCount:uint = 0;
        public function retain():uint { _referCount++; return _referCount; }
        public function release():uint { if (_referCount > 0) _referCount--; return _referCount; }
        public function get referCount():uint { return _referCount; }
    }
}

package com.tencent.morefun.framework.net {
    import com.tencent.morefun.framework.net.data.LoadTaskAssetInfo;
    import flash.utils.Dictionary;

    public class MultiThreadLoader {
        private static var _resources:Dictionary = new Dictionary(false);
        private static var _map:Dictionary = new Dictionary(false);

        public static function load(url:String):Object {
            if (!_map[url]) {
                _map[url] = new LoadTaskAssetInfo();
                _resources[url] = {conteudo: url};
            }
            return _resources[url];
        }
        public static function retainAsset(url:String):void { _map[url].retain(); }
        public static function releaseAsset(url:String):void { if (_map[url]) _map[url].release(); }
        public static function guardados():String {
            var urls:Array = [];
            for (var url:String in _resources) urls.push(url + _map[url].referCount);
            return urls.sort().join(",");
        }
    }
}

package com.tencent.morefun.framework.net {
    import com.tencent.morefun.framework.net.data.LoadTaskAssetInfo;
    import flash.utils.Dictionary;

    public class LoadManager {
        private static var _manager:Dictionary = new Dictionary();
        private var _map:Dictionary = new Dictionary();

        public static function getManager(name:String):LoadManager {
            if (!_manager[name]) _manager[name] = new LoadManager();
            return _manager[name];
        }
        public function loadTask(url:String, complete:Function):void {
            if (!_map[url]) _map[url] = new LoadTaskAssetInfo();
            var file:Object = MultiThreadLoader.load(url);
            _map[url].retain();
            MultiThreadLoader.retainAsset(url);
            complete(file, url);
        }
        public function releaseAsset(url:String):int {
            if (_map[url] && _map[url].referCount) {
                MultiThreadLoader.releaseAsset(url);
                return _map[url].release();
            }
            return -1;
        }
    }
}

package com.tencent.morefun.naruto.plugin.exui.base {
    import com.tencent.morefun.framework.net.LoadManager;
    import flash.display.Sprite;

    public class Image extends Sprite {
        internal static var _loader:LoadManager = LoadManager.getManager("image");
        protected var _url:String;
        protected var _content:Object;

        public function load(url:String):void {
            if (_url) dispose();
            _url = url;
            _loader.loadTask(url, processImage);
        }
        protected function processImage(file:Object, url:String):void { _content = file; }
        public function dispose():void {
            _loader.releaseAsset(_url);
            _url = null;
            _content = null;
        }
    }
}

package com.tencent.morefun.naruto.plugin.exui.base {
    public class ExImage extends Image {
    }
}

package com.tencent.morefun.naruto.mmefile.render {
    import com.tencent.morefun.framework.net.LoadManager;
    import flash.display.Sprite;

    public class MmeAssetRender extends Sprite {
        private static var loaderManager:LoadManager = LoadManager.getManager("mmeAssets");
        private var url:String;

        public function loadUrl(url:String):void {
            this.url = url;
            loaderManager.loadTask(url, function(file:Object, url:String):void {});
        }
    }
}

package com.tencent.morefun.framework.loader.mission {
    public class LoaderMission {
        private var _name:String;
        public function LoaderMission(name:String) { _name = name; }
        public function get name():String { return _name; }
    }
}

package com.tencent.morefun.framework.loader {
    import com.tencent.morefun.framework.loader.mission.LoaderMission;

    public class LoaderAssist {
        protected var _completQueue:Array = [];

        public function loadMission(name:String):void {
            for each (var mission:LoaderMission in _completQueue) if (mission.name == name) return;
            _completQueue.push(new LoaderMission(name));
        }
        public function removeMission(name:String, now:Boolean):void {
            for (var i:int = 0; i < _completQueue.length; i++) {
                if (_completQueue[i].name == name) {
                    _completQueue.splice(i, 1);
                    return;
                }
            }
        }
        public function guardados():String {
            var names:Array = [];
            for each (var mission:LoaderMission in _completQueue) names.push(mission.name);
            return names.sort().join(",");
        }
    }
}

package com.tencent.morefun.naruto.plugin.exui.base {
    import com.tencent.morefun.framework.loader.LoaderAssist;
    import flash.display.Sprite;
    import flash.utils.Dictionary;

    public class SWFImage extends Sprite {
        public static var urlRefMap:Dictionary = new Dictionary();
        public static var loader:LoaderAssist = new LoaderAssist();
        protected var m_url:String;
        protected var m_content_url:String;

        public function load(url:String, ready:Boolean = true):void {
            m_url = url;
            loader.loadMission(url);
            if (!ready) return;
            if (m_content_url) urlRefMap[m_content_url] = int(urlRefMap[m_content_url]) - 1;
            m_content_url = url;
            urlRefMap[url] = int(urlRefMap[url]) + 1;
        }
    }
}

package {
    import com.tencent.morefun.framework.net.LoadManager;
    import com.tencent.morefun.framework.net.MultiThreadLoader;
    import com.tencent.morefun.naruto.mmefile.render.MmeAssetRender;
    import com.tencent.morefun.naruto.plugin.exui.base.ExImage;
    import com.tencent.morefun.naruto.plugin.exui.base.Image;
    import com.tencent.morefun.naruto.plugin.exui.base.SWFImage;
    import flash.display.MovieClip;
    import flash.display.Sprite;

    public class Principal extends MovieClip {
        private static var fechada:Sprite = new Sprite();
        private static var telas:Principal;

        public function Principal() {
            telas = this;
            imagem(new Image(), "na_tela", this);
            imagem(new ExImage(), "derivada", this);
            imagem(new Image(), "janela_fechada", fechada);
            imagem(new Image(), "esquecida", null);
            imagem(new Image(), "de_dois", this);
            imagem(new Image(), "de_dois", null);
            imagem(new Image(), "devolvida", null).dispose();
            imagem(new Image(), "de_outro", null);
            LoadManager.getManager("plugin").loadTask("de_outro", function(file:Object, url:String):void {});

            var efeito:MmeAssetRender = new MmeAssetRender();
            efeito.loadUrl("efeito");
            addChild(efeito);
            new MmeAssetRender().loadUrl("efeito_esquecido");

            var animacao:SWFImage = new SWFImage();
            addChild(animacao);
            animacao.load("trocada");
            animacao.load("pulada", false);
            animacao.load("mostrada");
            animacao = new SWFImage();
            addChild(animacao);
            animacao.load("a_mostrar", false);
        }
        private function imagem(imagem:Image, url:String, onde:Sprite):Image {
            imagem.load(url);
            if (onde) onde.addChild(imagem);
            return imagem;
        }
        public static function arquivos(_:int):String { return MultiThreadLoader.guardados(); }
        public static function animacoes(_:int):String { return SWFImage.loader.guardados(); }
        // O jogo pede de novo uma imagem que foi solta, e depois a devolve.
        public static function pedir(_:int):String {
            var nova:Image = new Image();
            nova.load("esquecida");
            var antes:String = MultiThreadLoader.guardados();
            nova.dispose();
            return antes + "|" + MultiThreadLoader.guardados();
        }
    }
}
