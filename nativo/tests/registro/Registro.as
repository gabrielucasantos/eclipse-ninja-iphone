// Imita, com os mesmos nomes, o que o jogo guarda de uma luta do Teste do Ápice.
// Para refazer o registro.abc: veja src/esquecidos.rs.
package base {
    public class ApplicationData {
        public static var singleton:ApplicationData = new ApplicationData();
        public static var luta:Object = {isWin: false, startTime: -1, isWatch: false};
        public static var arena:Object = {arena_theme_info: null};
        public static var ninjas:Object = {bag: {list: []}};
        public function getModel(nome:String):Object {
            return nome == "ninja#0" ? ninjas : nome == "battleStart" ? luta : nome == "arena.IArena" ? arena : null;
        }
    }
}

package com.tencent.morefun.naruto.plugin.battle.data {
    public class BattleData {
        public static var singleton:BattleData = new BattleData();
        public var fightType:int;
        public var isReplay:Boolean;
        public var isSharedReplaying:Boolean;
    }
}

package com.tencent.morefun.naruto.plugin.battle.view {
    import flash.display.Sprite;

    public class BattleView extends Sprite {
        private var uiData:Object;
        private var fightOverView:Sprite;
        public function BattleView(uiData:Object) { this.uiData = uiData; }
        public function acabar():void { fightOverView = new Sprite(); }
    }
}

package {
    import flash.display.MovieClip;
    import base.ApplicationData;
    import com.tencent.morefun.naruto.plugin.battle.data.BattleData;
    import com.tencent.morefun.naruto.plugin.battle.view.BattleView;

    public class Principal extends MovieClip {
        private static var eu:Principal;
        private static var tela:BattleView;
        private static var lutas:int;
        private static var meus:Array;

        public function Principal() { eu = this; }

        private static function ninja(id:int):Object { return {id: id, isPetNinja: false}; }

        // Cada lado tem o principal, os três ninjas fora de ordem e uma invocação.
        private static function time(base:int):Array {
            return [ninja(base + 3), ninja(10000101), {id: 11000099, isPetNinja: true}, ninja(base + 1), ninja(base + 2)];
        }

        public static function lutar(tipo:int, patente:int):String {
            BattleData.singleton.fightType = tipo;
            BattleData.singleton.isReplay = false;
            ApplicationData.luta.isWatch = false;
            ApplicationData.luta.startTime = ++lutas;
            ApplicationData.arena.arena_theme_info = {level: patente};
            meus = time(11000000);
            tela = new BattleView({ours: [{ninjas: meus}], theirs: [{ninjas: time(11000010).sortOn("id")}]});
            eu.addChild(tela);
            return "";
        }

        // A formação normal; quem está nela tem o status ímpar.
        public static function formar(base:int):String {
            ApplicationData.ninjas.bag.list = [1, 2, 3].map(function(i:int, ..._):Object { return {id: base + i, status: 1}; });
            return "";
        }

        public static function cair(_:int):String { meus.shift(); meus.push(ninja(11000077)); return ""; }
        public static function repetir(_:int):String { BattleData.singleton.isReplay = true; return ""; }
        public static function assistir(_:int):String { ApplicationData.luta.isWatch = true; return ""; }
        public static function acabar(venceu:Boolean):String { ApplicationData.luta.isWin = venceu; tela.acabar(); return ""; }

        // O fim sem a tela do resultado.
        public static function encerrar(venceu:Boolean):String {
            ApplicationData.luta.isWin = venceu;
            ApplicationData.luta.isWatch = false;
            ApplicationData.luta.startTime = -1;
            return "";
        }

        public static function edicao(inicio:Number, fim:Number):String {
            ApplicationData.arena.arena_theme_info = {level: 1, beginTime: inicio, endTime: fim};
            return "";
        }

        public static function fechar(_:int):String {
            if (tela) eu.removeChild(tela);
            tela = null;
            ApplicationData.luta.startTime = -1;
            return "";
        }
    }
}
