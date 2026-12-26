// Imita, com os mesmos nomes, a luta do jogo e os dois botões dela. O servidor inverte o automático a cada
// pedido e responde no quadro seguinte. Para refazer o automatico.abc: veja src/esquecidos.rs.
package base {
    public class ApplicationData {
        public static var singleton:ApplicationData = new ApplicationData();
        public static var luta:Object = {isFighting: false, isWin: false, startTime: -1, isWatch: false};
        public function getModel(nome:String):Object { return nome == "battleStart" ? luta : null; }
    }
}

package com.tencent.morefun.naruto.plugin.battle.data {
    public class BattleData {
        public static var singleton:BattleData = new BattleData();
        public var fightType:int = 5;
        public var isReplay:Boolean;
        public var isSharedReplaying:Boolean;
        public var isAutoChallenge:Boolean;
    }
}

package com.tencent.morefun.naruto.plugin.battle.data {
    public class BattleTypeGroup {
        public static var automatico:Object = {};
        public static var veloz:Object = {};
        public static function isEnableAutoType(tipo:int):Boolean { return tipo != 15; }
        public static function getAutoStatus(tipo:int):Boolean { return automatico[tipo]; }
        public static function isEnableSpeedType(tipo:int):Boolean { return tipo != 15; }
        public static function getSpeedStatus(tipo:int):Boolean { return veloz[tipo]; }
    }
}

package com.tencent.morefun.naruto.plugin.battle.view {
    import flash.display.MovieClip;
    import flash.display.Sprite;

    public class BattleView extends Sprite {
        private var _uiShowing:Boolean = true;
        private var viewUI:Object = {skillPanelView: {visible: true}};
        private var autoFightBtn:Object = {visible: true, disable: false, selected: false};
        private var speedUpBtn:Object = {visible: true};
        private var fightOverView:Sprite;
        public function marcar(sim:Boolean):void { autoFightBtn.selected = sim; }
        public function travar():void { autoFightBtn.disable = true; }
        public function acabar():void { fightOverView = new Sprite(); }
    }
}

package com.tencent.morefun.naruto.plugin.battle.notice {
    public class Servidor {
        public static var pedidos:Array = [];
        public static var feitos:Array = [];
    }
}

package com.tencent.morefun.naruto.plugin.battle.notice {
    public class RequestAutoFightNotice {
        private var sim:Boolean;
        public function RequestAutoFightNotice(sim:Boolean) { this.sim = sim; }
        public function send():void { Servidor.pedidos.push("automatico"); Servidor.feitos.push("automatico:" + sim); }
    }
}

package com.tencent.morefun.naruto.plugin.battle.notice {
    public class RequestSpeedUpNotice {
        private var sim:Boolean;
        public function RequestSpeedUpNotice(sim:Boolean) { this.sim = sim; }
        public function send():void { Servidor.pedidos.push(sim ? "veloz" : "normal"); Servidor.feitos.push("veloz:" + sim); }
    }
}

package {
    import flash.display.MovieClip;
    import flash.events.Event;
    import base.ApplicationData;
    import com.tencent.morefun.naruto.plugin.battle.data.BattleData;
    import com.tencent.morefun.naruto.plugin.battle.data.BattleTypeGroup;
    import com.tencent.morefun.naruto.plugin.battle.notice.RequestAutoFightNotice;
    import com.tencent.morefun.naruto.plugin.battle.notice.RequestSpeedUpNotice;
    import com.tencent.morefun.naruto.plugin.battle.notice.Servidor;
    import com.tencent.morefun.naruto.plugin.battle.view.BattleView;

    public class Principal extends MovieClip {
        private static var usadas:Array = [RequestAutoFightNotice, RequestSpeedUpNotice];
        private static var eu:Principal;
        private static var tela:BattleView;
        private static var lutas:int;

        public function Principal() {
            eu = this;
            addEventListener(Event.ENTER_FRAME, atender);
        }

        private static function atender(_:Event):void {
            var tipo:int = BattleData.singleton.fightType;
            for each (var pedido:String in Servidor.pedidos) {
                if (pedido != "automatico") { BattleTypeGroup.veloz[tipo] = pedido == "veloz"; continue; }
                BattleTypeGroup.automatico[tipo] = !BattleTypeGroup.automatico[tipo];
                if (tela) tela.marcar(BattleTypeGroup.automatico[tipo]);
            }
            Servidor.pedidos = [];
        }

        public static function registro(_:int):String { return Servidor.feitos.join(" "); }

        // Ao abrir, o jogo repete sozinho o automático que estava ligado.
        public static function lutar(tipo:int):String {
            fechar(0);
            BattleData.singleton.fightType = tipo;
            ApplicationData.luta.isFighting = true;
            ApplicationData.luta.startTime = ++lutas;
            tela = new BattleView();
            if (BattleTypeGroup.automatico[tipo]) tela.marcar(true);
            eu.addChild(tela);
            return "";
        }

        public static function vencer(_:int):String {
            ApplicationData.luta.isWin = true;
            ApplicationData.luta.isFighting = false;
            tela.acabar();
            return "";
        }

        public static function fechar(_:int):String {
            if (tela) eu.removeChild(tela);
            tela = null;
            ApplicationData.luta.isFighting = false;
            ApplicationData.luta.startTime = -1;
            return "";
        }

        public static function assistir(_:int):String { ApplicationData.luta.isWatch = true; return ""; }
    }
}
