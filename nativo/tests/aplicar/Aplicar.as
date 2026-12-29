// Imita, com os mesmos nomes, os comandos da formação. `Servidor` responde um por quadro e recusa o que o app nunca
// deve pedir: pôr em casa ocupada, tirar o principal e passar de quatro. Para refazer o aplicar.abc: veja src/esquecidos.rs.
package com.tencent.morefun.framework.base {
    public class Command {
        public var ecode:int;
        public var errorCode:int;
        public var formation:Object;
        private var isEnd:Boolean;
        public function call():void { Servidor.fila.push(this); }
        public function isFinish():Boolean { return isEnd; }
        public function finish():void { isEnd = true; }
        public function responder():void { finish(); }
    }
}

package com.tencent.morefun.framework.base {
    public class Servidor {
        public static var fila:Array = [];
        public static var feitos:Array = [];
        public static var limite:int = 1000;
        public static var mexidas:int;
        public static var recusa:int;
        public static var trava:int = 1000;
        public static var perde:int;
        public static var sinal:int = 1;
        // O principal é o 0. Ele e o 2 estão um na casa que o outro vai querer.
        public static var casas:Object = {0: 8, 2: 2, 3: 5, 4: 1};
        private static const VEZES:Array = [2, 5, 8, 1, 4, 7, 0, 3, 6];

        public static function atender():void {
            if (fila.length == 0 || limite <= 0) return;
            limite--;
            fila.shift().responder();
        }
        public static function formacao():Object {
            var arranges:Array = [];
            for (var quem:String in casas) {
                var id:uint = int(quem) == 0 ? 10000101 : int(quem) * 10;
                arranges.push({ninjaId: id, sequence: int(quem), location: casas[quem], order: sinal * (1 + VEZES.indexOf(casas[quem])) + 10});
            }
            return {arranges: arranges, maxFormationNum: 4};
        }
        // 0 se deu certo.
        public static function mexer(cmd:uint, quem:uint, casa:uint):int {
            mexidas++;
            if (mexidas == recusa || mexidas >= trava) return 77;
            var quantos:int = 0;
            for (var outro:String in casas) {
                quantos++;
                if (cmd == 0 && casas[outro] == casa) return 78;
            }
            if (cmd == 1) {
                if (quem == 0 || casas[quem] == undefined) return 79;
                delete casas[quem];
            } else {
                if (casas[quem] == undefined && quantos >= 4) return 80;
                casas[quem] = casa;
            }
            return mexidas == perde ? 1 : 0;
        }
        public static function registro():String {
            var lista:Array = [];
            for (var quem:String in casas) lista.push(quem + ":" + casas[quem]);
            return feitos.join(" ") + " | " + lista.sort().join(" ");
        }
    }
}

package base {
    import com.tencent.morefun.framework.base.Rotina;
    public class ApplicationData {
        public static var singleton:ApplicationData = new ApplicationData();
        public static var tema:Object = {arena_theme_info: null};
        // Da segunda classe.
        public var selfInfo:Object = {level: 69, professions: 2, money: 1000, yuanbao: 50, dianquan: 20, strength: 100, maxStrength: 200};
        public var openBaoju:int = 1;
        public function get globelInfo():Object { return Rotina.cena; }
        public function getModel(nome:String):Object {
            switch (nome) {
                case "arena.IArena": return tema;
                case "home": return Rotina.casa;
                case "team": return Rotina.equipe;
                case "activityHub": return Rotina.atividade;
            }
            return null;
        }
    }
}

package ninja.command {
    import com.tencent.morefun.framework.base.Command;
    import com.tencent.morefun.framework.base.Servidor;
    public class OperateFormationCommand extends Command {
        private var cmd:uint, sequence:uint, location:uint, id:uint;
        public function OperateFormationCommand(cmd:uint, sequence:uint, location:uint, id:uint, ninjaSourceType:int = -1) {
            this.cmd = cmd;
            this.sequence = sequence;
            this.location = location;
            this.id = id;
        }
        override public function responder():void {
            Servidor.feitos.push(cmd == 1 ? "tira:" + sequence + ":" + id : "poe:" + sequence + ":" + location + ":" + id);
            errorCode = Servidor.mexer(cmd, sequence, location);
            if (errorCode == 0) formation = Servidor.formacao();
            finish();
        }
    }
}

package ninja.command {
    import com.tencent.morefun.framework.base.Command;
    import com.tencent.morefun.framework.base.Servidor;
    public class RequestFormationCommand extends Command {
        private var id:uint;
        public function RequestFormationCommand(id:uint) { this.id = id; }
        override public function responder():void {
            Servidor.feitos.push("ve:" + id);
            formation = Servidor.formacao();
            finish();
        }
    }
}

package ninja.command {
    import com.tencent.morefun.framework.base.Command;
    import com.tencent.morefun.framework.base.Servidor;
    public class RequestFormationTroopCommand extends Command {
        public var packageNinjas:Array = [];
        public var storageNinjas:Array = [];
        private var sourceType:int;
        public function RequestFormationTroopCommand(sourceType:int, flag:int = 2, formationType:int = -1) { this.sourceType = sourceType; }
        private static function ninja(id:uint, sequence:uint, lado:int = 1):Object {
            return {id: id, sequence: sequence, cfg: {occupyWidth: lado, occupyHeight: lado, ninjaSeries: sequence}};
        }
        override public function responder():void {
            Servidor.feitos.push("tudo:" + sourceType);
            packageNinjas = [ninja(10000101, 0), ninja(20, 2), ninja(30, 3), ninja(40, 4)];
            storageNinjas = [ninja(50, 5), ninja(60, 6), ninja(70, 7), ninja(80, 8, 2)];
            // No jogo pode vir uma formação velha, e sem erro nenhum.
            formation = {arranges: [{ninjaId: 70, sequence: 7, location: 0, order: 1}], maxFormationNum: 4};
            finish();
        }
    }
}

package majorRole.model {
    // Como no jogo: só pede ao servidor o que está marcado como velho, e a resposta troca a página inteira.
    public class TalentSkillModel {
        public var page:int;
        public var beast:int;
        public var talentPageData:Object;
        public var respondido:Boolean;
        public function isResponsed():Boolean { return respondido; }
    }
}

package majorRole.model {
    import com.tencent.morefun.framework.base.Talentos;
    public class TalentSkillManager {
        public static var instance:TalentSkillManager = new TalentSkillManager();
        public var currentTalentPage:int = 1;
        public var talentDict:Object = {1: new TalentSkillModel(), 19: new TalentSkillModel()};
        public function markAllTalentNeedRsync():void { for each (var model:TalentSkillModel in talentDict) model.respondido = false; }
        public function getTalentAndListen(type:int, listener:Function, refresh:Boolean):Array {
            var page:int = type == 24 ? 19 : 1;
            if (listener == null && refresh && !talentDict[page].respondido) Talentos.fila.push(page);
            return [];
        }
    }
}

package majorRole.datas {
    public class TalentData {
        public var pageIndex:int;
        public var pages:Array;
    }
}

package com.tencent.morefun.naruto.plugin.majorRole.commands {
    import com.tencent.morefun.framework.base.Command;
    import majorRole.datas.TalentData;
    public class RequestSetTalentCommand extends Command {
        public var talentData:TalentData;
        public function RequestSetTalentCommand(talentData:TalentData) { this.talentData = talentData; }
    }
}

package serverProto.talent {
    public class ProtoSetTalentGroup {
        public var groupIndex:uint;
        public var skillIndex:uint;
    }
}

package serverProto.talent {
    public class ProtoSetTalentPage {
        public var pageIndex:uint, awakenSkillIndex:uint, commonSkillIndex:uint;
        public var chaseSummonMonsterId:int, chosenMaskRole:int;
        public var pageName:String;
        public var talentGroups:Array;
    }
}

package serverProto.talent {
    public class ProtoSetTalentRequest { public var talentPages:Array; }
}

package serverProto.talent {
    public class ProtoSetTalentResponse { public var ret:Object; }
}

// Antes de quem cria um: as classes começam na ordem deste arquivo.
package base {
    import flash.utils.Dictionary;
    public class GameServer {
        private var m_callBackProtocolMap:Dictionary = new Dictionary();
        private var livres:Object = {};
        public function registerBusy(cmd:uint, ignora:Boolean, repete:Boolean):void { livres[cmd] = ignora && !repete; }
        public function addProtocolListener(cmd:uint, ouve:Function, priority:int = 0):void {
            if (!m_callBackProtocolMap[cmd]) m_callBackProtocolMap[cmd] = [];
            m_callBackProtocolMap[cmd].push({callback: ouve, priority: priority});
        }
        public function removeProtocolListener(cmd:uint, ouve:Function):void {
            var lista:Array = m_callBackProtocolMap[cmd];
            for (var i:int = lista.length - 1; i >= 0; i--) if (lista[i].callback == ouve) lista.splice(i, 1);
        }
        public function pronto(cmd:uint):Boolean { return livres[cmd] && m_callBackProtocolMap[cmd] && m_callBackProtocolMap[cmd].length == 1; }
        public function quantos():int {
            var total:int = 0;
            for each (var lista:Array in m_callBackProtocolMap) total += lista.length;
            return total;
        }
    }
}

package base {
    import com.tencent.morefun.framework.base.Resto;
    import com.tencent.morefun.framework.base.Talentos;
    public class ProtocalUtil {
        public static var instance:ProtocalUtil = new ProtocalUtil();
        private var _gameServer:GameServer = new GameServer();
        public function sendMessage(id:uint, pedido:Object, resposta:Object, dados:Object, repete:Boolean = true, conexao:int = 0):void {
            if (!repete || conexao != 0) throw new Error("pedido errado");
            if (id == 196658) { Talentos.fila.push([pedido, resposta, dados]); return; }
            // Sem ouvinte e sem dispensar a espera, a tela do jogo travaria.
            if (!_gameServer.pronto(id)) throw new Error("sem ouvinte");
            Resto.fila.push([id, pedido, resposta, dados]);
        }
        public function ouvintes():int { return _gameServer.quantos(); }
    }
}

package com.tencent.morefun.framework.base {
    import com.tencent.morefun.naruto.plugin.majorRole.commands.RequestSetTalentCommand;
    import majorRole.model.TalentSkillManager;
    import serverProto.talent.*;
    public class Talentos {
        public static var fila:Array = [];
        public static var feitos:Array = [];
        // A escolha de cada linha e a invocação, por página.
        public static var paginas:Object = {1: [0, 0, 0, 0, 0, 1], 19: [0, 0, 0, 0, 0, 1]};
        // 1 cala antes de fazer, 2 cala depois, 3 diz que fez e não faz, 4 esconde a invocação, 5 recusa a invocação,
        // 6 pede a segunda senha, 7 recusa tudo, 8 não mostra nada, 9 mostra outra página.
        public static var modo:int;

        public static function atender():void {
            if (fila.length == 0) return;
            var pedido:Object = fila.shift();
            if (pedido is Array) mudar(pedido[0], pedido[1], pedido[2]);
            else if (modo != 8) mostrar(int(pedido));
        }
        // A linha 0 tem as habilidades 1 a 4, a 1 de 11 a 14, e assim vai. A última de cada uma só libera no 70.
        private static function grupo(linha:int, page:int):Object {
            var skillDatas:Array = [];
            for (var i:int = 0; i < 4; i++) skillDatas.push({id: linha * 10 + i + 1, unlockLevel: i == 3 ? 70 : 1, selected: paginas[page][linha] == i});
            return {skillDatas: skillDatas};
        }
        private static function mostrar(page:int):void {
            var model:Object = TalentSkillManager.instance.talentDict[page];
            var outra:int = modo == 9 ? 2 : page;
            model.page = outra;
            model.beast = modo == 4 ? 0 : 20000710 + paginas[page][5];
            model.talentPageData = {index: outra, name: "Página", chosenMaskRole: 7, cohensionNinjaId: Resto.ajuda, specialGroupData: grupo(0, page), normalGroupData: grupo(1, page),
                skillGroupDatas: [grupo(2, page), grupo(3, page), grupo(4, page)]};
            model.respondido = true;
        }
        private static function mudar(pedido:ProtoSetTalentRequest, resposta:ProtoSetTalentResponse, dados:RequestSetTalentCommand):void {
            var nova:ProtoSetTalentPage = pedido.talentPages[0];
            var escolhas:Array = [nova.awakenSkillIndex, nova.commonSkillIndex];
            for each (var grupo:ProtoSetTalentGroup in nova.talentGroups) escolhas[2 + grupo.groupIndex] = grupo.skillIndex;
            feitos.push(nova.pageIndex + ":" + nova.pageName + ":" + nova.chosenMaskRole + ":" + escolhas.join("") + ":" + nova.chaseSummonMonsterId);
            if (modo == 1) return;
            if (modo == 7 || modo == 6 || modo == 5 && nova.chaseSummonMonsterId) {
                resposta.ret = {code: modo == 6 ? -15 : 9, msg: modo == 7 ? "" : "não pode"};
                return;
            }
            if (modo != 3) {
                escolhas.push(nova.chaseSummonMonsterId ? nova.chaseSummonMonsterId - 20000000 : paginas[nova.pageIndex][5]);
                paginas[nova.pageIndex] = escolhas;
            }
            if (modo == 2) return;
            resposta.ret = {code: 0, msg: ""};
            if (dados.talentData.pageIndex != nova.pageIndex || dados.talentData.pages.length != 0) throw new Error("dados errados");
            dados.finish();
        }
    }
}

// As resistências: o principal é fraco em relâmpago.
package ninja.command {
    import com.tencent.morefun.framework.base.Command;
    public class RequestNinjaDetailCommand extends Command {
        public var ninjaInfos:Array = [];
        private var quais:Array;
        public function RequestNinjaDetailCommand(quais:Array) { this.quais = quais; }
        override public function responder():void {
            for each (var quem:int in quais) {
                ninjaInfos.push({sequence: quem, detail: {waterResist: 0, fireResist: 0, windResist: 0, thunderResist: quem == 0 ? -17 : 0, earthResist: 0}});
            }
            finish();
        }
    }
}

// O resto: tática (1), ajuda ninja (2), equipamentos (3), Assist Links (4) e tesouros (5).
package base {
    public class PlayerKeyUtils { public static function selfIsSpecial():Boolean { return false; } }
}

package hud.utils {
    public class HudUtils { public static function isHudOpened(qual:int):Boolean { return qual == 139 || qual == 26 || qual == 121; } }
}

package com.netease.protobuf {
    public class UInt64 {
        public var low:uint, high:uint;
        public function UInt64(low:uint = 0, high:uint = 0) { this.low = low; this.high = high; }
    }
}

package serverProto.inc { public class EmptyRspStruct { public var ret:Object; } }
package serverProto.ninjaCohesion { public class ProtoCohesionNinjaReq { public var cmd:int, ninjaId:int, ninjaSourceType:int; } }
package serverProto.tactic { public class ProtoSetCurrentTacticReq { public var ninjaSourceType:int, tacticIdx:int; } }
package serverProto.tactic { public class ProtoSetCurrentTacticRsp { public var ret:Object; } }
package serverProto.assistCard { public class ProtoAssistCardFormReq { public var ninjaSeq:int; } }
package serverProto.assistCard {
    public class ProtoAssistCardFormRsp {
        public var ret:Object, assistCardFormDetail:Object;
        public var ownCardList:Array, ratioList:Array, assistCardFormElemAttr:Array;
    }
}
package serverProto.assistCard {
    public class ProtoAssistCardFormDoReq { public var ninjaSeq:int, formPos:int, cardId:int; public var positive:Boolean; }
}
package serverProto.assistCard { public class ProtoAssistCardFormDoRsp { public var ret:Object; } }
package serverProto.bag { public class ProtoGetBagListReq { public var typeList:Array; } }
package serverProto.bag { public class ProtoGetBagListRsp { public var ret:Object, bagInfo:Object; } }
package serverProto.baoju { public class ProtoBaojuOpenUIRequest { public var independenceBaojuType:int; } }
package serverProto.baoju { public class ProtoBaojuOpenUIResponse { public var retInfo:Object, formationBaojuInfo:Object, isNeedNewGuild:Boolean; } }
package serverProto.baoju {
    public class ProtoBaojuOperateRequest {
        public var cmdId:int, ninjaSeq:int, independenceBaojuType:int, index:int;
        public var baojuSeqList:Array;
    }
}
package serverProto.baoju { public class ProtoBaojuOperateResponse { public var retInfo:Object; } }

package tactic.command {
    import com.tencent.morefun.framework.base.*;
    public class TacticQueryCommand extends Command {
        public var model:Object = {list: []};
        public function TacticQueryCommand(sourceType:int) { if (sourceType != 1) throw new Error("formação errada"); }
        override public function call():void { Resto.fila.push(this); }
        override public function responder():void {
            var usa:int = Resto.tatica;
            // A do lobo tem o mesmo nome de propósito, e a 4 ainda não foi aprendida.
            model.list = [{index: 15, level: 1, using: false, name: "Vento"}, {index: 2, level: 3, using: usa == 2, name: "Fogo"},
                {index: 3, level: 1, using: usa == 3, name: "Vento"}, {index: 4, level: 0, using: false, name: "Terra"}];
            finish();
        }
    }
}

package ninja.command {
    import com.tencent.morefun.framework.base.*;
    public class RequestNinjaPackageCommand extends Command {
        public var ninjas:Array;
        public function RequestNinjaPackageCommand(sourceType:int) {}
        override public function call():void { Resto.fila.push(this); }
        override public function responder():void { ninjas = Resto.vestidos([0, 2, 5]); finish(); }
    }
}

package ninja.command {
    import com.tencent.morefun.framework.base.*;
    public class RequestNinjaStorageCommand extends Command {
        public var ninjas:Array;
        public function RequestNinjaStorageCommand(sourceType:int) {}
        override public function call():void { Resto.fila.push(this); }
        // O 5 vem nas duas listas, como pode vir no jogo.
        override public function responder():void { ninjas = Resto.vestidos([3, 5, 6]); finish(); }
    }
}

package bag.command {
    import com.tencent.morefun.framework.base.*;
    public class GetBagTabDataCommand extends Command {
        public var data:Array;
        public function GetBagTabDataCommand(aba:int, novo:Boolean) { if (aba != 3 || !novo) throw new Error("aba errada"); }
        override public function call():void { Resto.fila.push(this); }
        override public function responder():void { data = Resto.pecasDe(-1); finish(); }
    }
}

package equipment.cmd {
    import com.tencent.morefun.framework.base.*;
    public class EquipCommand extends Command {
        private var quem:int, peca:String;
        public function EquipCommand(quem:int, peca:String) { this.quem = quem; this.peca = peca; }
        override public function call():void { Resto.fila.push(this); }
        override public function responder():void { Resto.vestir(this, quem, peca, true); }
    }
}

package equipment.cmd {
    import com.tencent.morefun.framework.base.*;
    public class UnequipCommand extends Command {
        private var quem:int, peca:String;
        public function UnequipCommand(quem:int, peca:String) { this.quem = quem; this.peca = peca; }
        override public function call():void { Resto.fila.push(this); }
        override public function responder():void { Resto.vestir(this, quem, peca, false); }
    }
}

package com.tencent.morefun.framework.base {
    import base.ApplicationData;
    public class Resto {
        public static var fila:Array = [];
        public static var feitos:Array = [];
        // 1 recusa a primeira mudança, 2 cala depois de fazer a primeira, 3 cala sem fazer, 4 pede a segunda senha, 5 recusa todas
        // menos a primeira, 6 diz que fez e não faz, 7 gasta moedas, 8 não mostra nada, 9 recusa da segunda à quinta.
        public static var falha:Array = [0, 0, 0, 0, 0, 0];
        private static var vezes:Array = [0, 0, 0, 0, 0, 0];
        public static var tatica:int = 2;
        public static var ajuda:int = 5;
        // Peça: a força e o dono; -1 é a bolsa. O segundo algarismo é o lugar.
        public static var forca:Object = {"9007199254740993": 10, "9007199254740995": 50, 13: 30, 14: 20, 15: 40, 25: 7};
        public static var dono:Object = {"9007199254740993": 0, "9007199254740995": 3, 13: 5, 14: -1, 15: -1, 25: 3};
        private static var lugar:Object = {"9007199254740993": 1, "9007199254740995": 1, 13: 1, 14: 1, 15: 1, 25: 2};
        // Carta: o nível e onde está, ou nada.
        private static var cartas:Object = {14700001: 9, 14700002: 5, 14700003: 5, 14700004: 4, 14700005: 3, 14700006: 1};
        public static var links:Object = {14700001: "3:0", 14700006: "0:2"};
        // Tesouro: a qualidade e onde está.
        private static var tesouros:Object = {101: 2, 102: 4, 103: 3};
        public static var postos:Object = {101: "0:0", 102: "6:3"};
        private static const LUGARES:Array = [0, 2, 5, 6];

        public static function atender():void {
            if (fila.length == 0) return;
            var pedido:Object = fila.shift();
            if (!(pedido is Array)) { if (!(falha[pedido.toString().indexOf("Tactic") >= 0 ? 1 : 3] == 8)) pedido.responder(); return; }
            var p:Object = pedido[1], r:Object = pedido[2];
            switch (pedido[0]) {
                case 217602:
                    if (p.ninjaSourceType != 1) throw new Error("formação errada");
                    r.ret = mudar(1, "tatica:" + p.tacticIdx, function():void { tatica = p.tacticIdx; });
                    break;
                case 197169:
                    if (p.cmd != 1 || p.ninjaSourceType != 1) throw new Error("comando proibido");
                    r.ret = mudar(2, "ajuda:" + p.ninjaId, function():void { ajuda = p.ninjaId; });
                    break;
                case 196800: if (falha[4] != 8) lerLinks(p.ninjaSeq, r); break;
                case 196801:
                    r.ret = mudar(4, (p.positive ? "liga:" : "desliga:") + p.ninjaSeq + ":" + p.formPos + ":" + p.cardId, function():void {
                        por(links, p.positive, p.ninjaSeq + ":" + p.formPos, p.cardId);
                    });
                    break;
                case 196644:
                    if (p.typeList.length != 1 || p.typeList[0] != 15) throw new Error("bolsa errada");
                    if (falha[5] != 8) lerTesouros(r);
                    break;
                case 261640:
                    if (pedido[3] != p.independenceBaojuType) throw new Error("sem o conjunto");
                    lerPostos(p.independenceBaojuType, r);
                    break;
                case 261641:
                    if (p.independenceBaojuType != 4 && p.independenceBaojuType != 14 || p.baojuSeqList.length != 1 || p.baojuSeqList[0].high != 1) throw new Error("conjunto errado");
                    var qual:uint = p.baojuSeqList[0].low;
                    r.retInfo = mudar(5, (p.cmdId == 0 ? "da:" : "tira:") + p.ninjaSeq + ":" + p.index + ":" + qual, function():void {
                        por(postos, p.cmdId == 0, p.ninjaSeq + ":" + p.index, qual);
                    });
                    break;
                default: Rotina.responder(pedido[0], p, r);
            }
        }
        // A resposta, ou nada se ela se perde.
        private static function mudar(etapa:int, texto:String, fazer:Function):Object {
            var vez:int = ++vezes[etapa], como:int = falha[etapa];
            feitos.push(texto);
            if (como == 4) return {code: -15, msg: ""};
            if (como == 1 && vez == 1 || como == 5 && vez > 1 || como == 9 && vez > 1 && vez < 6) return {code: 9, msg: "não pode"};
            if (como == 3 && vez == 1) return null;
            if (como != 6) fazer();
            if (como == 7) ApplicationData.singleton.selfInfo.money -= 30;
            return como == 2 && vez == 1 ? null : {code: 0, msg: ""};
        }
        // Nunca por cima de outra, nem a mesma em dois lugares, nem tirar de onde não está.
        private static function por(onde:Object, poe:Boolean, posto:String, qual:uint):void {
            for (var outra:String in onde) if (poe && (onde[outra] == posto || uint(outra) == qual)) throw new Error("ocupado " + posto);
            if (!poe && onde[qual] != posto) throw new Error("não está lá");
            if (poe) onde[qual] = posto; else delete onde[qual];
        }
        public static function pecasDe(quem:int):Array {
            var lista:Array = [];
            for (var id:String in dono) {
                if (dono[id] != quem) continue;
                var item:Object = {id: 11000000 + lugar[id] * 1000, sequenceId: id, level: 1, forgeLevel: 0, quality: 1, gems: [], stones: [], fumoInfo: null};
                for (var i:int = 1; i <= 5; i++) {
                    item["val" + i] = i == 2 ? forca[id] : 0;
                    item["upgradeVal" + i] = item["fixed" + i] = item["forgePropVal" + i] = item["forgeQualityVal" + i] = 0;
                }
                lista.push(item);
            }
            return lista;
        }
        public static function vestidos(quais:Array):Array {
            var lista:Array = [];
            for each (var quem:int in quais) lista.push({sequence: quem, hireLeftCd: 0, equipments: pecasDe(quem)});
            return lista;
        }
        public static function vestir(comando:Command, quem:int, peca:String, poe:Boolean):void {
            var ret:Object = mudar(3, (poe ? "veste:" : "despe:") + quem + ":" + peca, function():void {
                if (dono[peca] == undefined || !poe && dono[peca] != quem) throw new Error("peça errada " + peca);
                if (poe) for (var outra:String in dono) if (dono[outra] == quem && lugar[outra] == lugar[peca]) dono[outra] = -1;
                dono[peca] = poe ? quem : -1;
            });
            // O jogo desiste de esperar com o erro 1.
            if (ret == null) comando.ecode = 1; else comando.errorCode = ret.code;
            comando.finish();
        }
        private static function lerLinks(quem:int, r:Object):void {
            r.assistCardFormDetail = {ninjaSeq: quem, assistLvl: 0, formSkillId: 0};
            r.ownCardList = [];
            r.ratioList = [];
            r.assistCardFormElemAttr = [];
            var carta:String;
            for (carta in cartas) r.ownCardList.push({id: uint(carta), lvl: cartas[carta], yokerVal: 1});
            for (carta in links) {
                var posto:Array = links[carta].split(":");
                r.assistCardFormElemAttr.push({ninjaSeq: int(posto[0]), assistList: [{id: int(posto[1]), cardInfo: {id: uint(carta)}}]});
            }
            r.ret = {code: 0, msg: ""};
        }
        private static function lerTesouros(r:Object):void {
            var lista:Array = [];
            for (var qual:String in tesouros) {
                lista.push({sequence: {low: uint(qual), high: 1}, quality: tesouros[qual], level: 1, specialityDataList: [],
                    attr: {hp: 1, bodyAttack: 1, bodyDefense: 1, ninjaAttack: 1, ninjaDefense: 1}});
            }
            r.bagInfo = {baojuList: lista};
            r.ret = {code: 0, msg: ""};
        }
        private static function lerPostos(conjunto:int, r:Object):void {
            var lista:Array = [];
            for (var i:int = 0; i < LUGARES.length; i++) {
                var info:Object = null;
                for (var qual:String in postos) if (postos[qual] == LUGARES[i] + ":" + i) info = {id: 7, level: 1, sequence: {low: uint(qual), high: 1}};
                lista.push({ninjaSequence: LUGARES[i], ninjaId: 9, index: i, bagBaojuInfo: info});
            }
            r.isNeedNewGuild = false;
            r.formationBaojuInfo = {ninjaBaojuList: lista};
            r.retInfo = {code: 0, msg: ""};
        }
        private static function lista(de:Object):String {
            var tudo:Array = [];
            for (var qual:String in de) tudo.push(qual + "=" + de[qual]);
            return tudo.sort().join(" ");
        }
        public static function registro():String {
            return feitos.join(" ") + " | " + [tatica, ajuda, lista(dono), lista(links), lista(postos)].join(" | ");
        }
    }
}

// A rotina diária: a casa, as missões, a árvore, a loja de presentes, as fontes e a atividade.
package world { public class SceneConfig { public static function isHomeScene(id:int):Boolean { return id == 9; } } }
package task.utils { public class TaskUtils { public static var model:Object = {isEscorting: false}; } }
package serverProto.inc { public class EmptyMessage {} }
package serverProto.inc { public class ProtoPlayerKey { public var uin:uint, roleId:uint, svrId:uint; } }
package serverProto.familyNinja { public class ProtoFamilyNinjaChatAllReq {} }
package serverProto.familyNinja { public class ProtoFamilyNinjaChatAllRsp { public var retInfo:Object; } }
package serverProto.familyNinja { public class ProtoFamilyNinjaGiftStoreQueryReq {} }
package serverProto.familyNinja { public class ProtoFamilyNinjaGiftStoreQueryRsp { public var retInfo:Object, storeInfo:Object; } }
package serverProto.familyNinja { public class ProtoFamilyNinjaGiftStoreBuyItemReq { public var itemId:uint, num:uint; } }
package serverProto.familyNinja { public class ProtoFamilyNinjaGiftStoreBuyItemRsp { public var retInfo:Object, storeInfo:Object; } }
package serverProto.family { public class ProtoDispatchNinjaQueryRsp { public var ret:Object; public var remainAwardCount:int; public var dispatchRecord:Array, tasks:Array; } }
package serverProto.family { public class ProtoDispatchNinjaFriendAwardReq { public var type:int, idx:int; } }
package serverProto.family { public class ProtoDispatchNinjaFriendAwardRsp { public var ret:Object; } }
package serverProto.family { public class ProtoDispatchNinjaAwardReq { public var idx:int; } }
package serverProto.family { public class ProtoDispatchNinjaAwardRsp { public var ret:Object; } }
package serverProto.family { public class ProtoWishTreeQueryFriendListRsp { public var ret:Object; public var friendList:Array; } }
package serverProto.family { public class ProtoQueryWishTreeRsp { public var ret:Object, wishTreeState:Object; public var canWish:int; public var wishAwards:Array; } }
package serverProto.family { public class ProtoWishTreeWishReq { public var awardIdx:int; } }
package serverProto.family { public class ProtoWishTreeWishRsp { public var ret:Object; } }
package serverProto.family { public class ProtoWaterWishTreeRsp { public var ret:Object; } }
package serverProto.family { public class ProtoQueryFriendHelpRecordRsp { public var ret:Object; public var canOneKeyWater:int; } }
package serverProto.family { public class ProtoOneKeyWaterRsp { public var ret:Object; } }
package serverProto.activityHub { public class ProtoExchangeStoreReq { public var id:int; } }
package serverProto.activityHub { public class ProtoExchangeStoreRsp { public var retInfo:Object; } }

package com.tencent.morefun.framework.base {
    import base.ApplicationData;
    import serverProto.inc.ProtoPlayerKey;
    public class Rotina {
        // O que ainda vai acontecer, uma coisa por quadro.
        public static var depois:Array = [];
        public static var feitos:Array = [];
        // Por mensagem: "recusa", "cala", "senha" ou "cobra".
        public static var estraga:Object = {};
        public static var cena:Object = {sceneId: 1, sceneToId: 1};
        public static var equipe:Object = {isJoined: false};
        public static var casa:Object = {ninjaData: null, bathData: {isBathing: false, restSec: 600, restHelpBathTimes: 2}};
        public static var atividade:Object = {activePoint: 0, dailyItemStore: null};
        public static var aberta:Object;
        public static var ninjas:Array = [{refreshFlag: true, chatFlag: false, level: 8}, {refreshFlag: true, chatFlag: false, level: 3}];
        // Um dia parado não tem nada a fazer.
        public static var parado:Boolean;
        private static var missoes:Array = [{taskStatus: 2, friendId: {uin: 1, roleId: 1, svrId: 5}}, {taskStatus: 0, friendId: null}, {taskStatus: 1, friendId: {uin: 2, roleId: 1, svrId: 5}}];
        private static var deAmigos:Array = [{awardStatus: 1}, {awardStatus: 0}];
        private static var amigos:Array = [amigo(1, 50, 1), amigo(2, 100, 1), amigo(3, 10, 0), amigo(4, 80, 1)];
        private static var arvore:Object = {madura: 1, agua: 0, ajudas: 2, devolver: 1};
        private static var loja:Array = [item(1, 11000001, 300), item(2, 11100002, 5), item(3, 11000001, 200, 1), item(4, 11000001, 400), item(5, 10000001, 1), item(6, 11000001, 90000)];
        private static var baus:Array = [{id: 1, needPoint: 20, exchangeCount: 1}, {id: 2, needPoint: 40, exchangeCount: 0}, {id: 3, needPoint: 60, exchangeCount: 0}, {id: 4, needPoint: 80, exchangeCount: 0}];

        private static function amigo(uin:uint, rende:int, regar:int):Object {
            return {friendKey: {uin: uin, roleId: 1, svrId: 5}, friendName: "Amigo " + uin, friendLvl: 60 + uin, canWatering: regar, friendLevelCoin: rende, roleLevelCoin: 1};
        }
        private static function item(id:uint, paga:uint, quanto:int, vendido:int = 0):Object {
            return {sellFlag: vendido, itemId: id, itemNum: 1, needItemId: paga, needItemNum: quanto};
        }
        public static function parar():void {
            parado = true;
            ninjas = [];
            missoes = [{taskStatus: 1, friendId: {uin: 1, roleId: 1, svrId: 5}}];
            deAmigos = [];
            arvore = {madura: 0, agua: 0, ajudas: 0, devolver: 0};
            loja = [item(2, 11100002, 5)];
            baus = [{id: 4, needPoint: 80, exchangeCount: 0}];
            ApplicationData.singleton.selfInfo.strength = 200;
        }
        public static function atender():void { if (depois.length) depois.shift()(); }
        // A resposta, ou nada se ela se perde. Os números vão no registro.
        public static function mudar(qual:uint, texto:String, fazer:Function):Object {
            if (cena.sceneId != 9 && qual != 261921) throw new Error("fora de casa " + qual);
            feitos.push(texto);
            var como:String = estraga[qual];
            if (como == "recusa") return {code: 9, msg: "não pode"};
            if (como == "senha") return {code: -15, msg: ""};
            if (como == "cala") return null;
            fazer();
            if (como == "cobra") ApplicationData.singleton.selfInfo.money -= 30;
            return {code: 0, msg: ""};
        }
        private static function ganhar(moedas:int):void { ApplicationData.singleton.selfInfo.money += moedas; }
        private static function ler(qual:uint):Object {
            var como:String = estraga[qual];
            return como == "cala" ? null : como == "recusa" ? {code: 9, msg: "não pode"} : {code: 0, msg: ""};
        }
        public static function responder(qual:uint, p:Object, r:Object):void {
            switch (qual) {
                case 260873:
                    r.retInfo = mudar(qual, "sauda", function():void { for each (var n:Object in ninjas) if (n.level >= 8) n.chatFlag = true; });
                    break;
                case 199425:
                    r.remainAwardCount = 3;
                    r.dispatchRecord = deAmigos;
                    r.tasks = missoes;
                    r.ret = ler(qual);
                    break;
                case 199433:
                    if (p.type != 1 || p.idx != 0) throw new Error("pedido errado");
                    r.ret = mudar(qual, "recebe-amigos", function():void { deAmigos = []; ganhar(70); });
                    break;
                case 199427:
                    if (missoes[p.idx].taskStatus != 2) throw new Error("não acabou");
                    r.ret = mudar(qual, "recebe:" + p.idx, function():void { missoes[p.idx] = {taskStatus: 0, friendId: null}; ganhar(100); });
                    break;
                case 199450: r.friendList = amigos; r.ret = ler(qual); break;
                case 199445:
                    r.canWish = arvore.madura;
                    r.wishTreeState = {treeLevel: 2, canWater: arvore.agua, leftHelpNum: arvore.ajudas};
                    r.wishAwards = [{wishItems: [{itemId: 11100002}]}, {wishItems: [{itemId: 10800057}, {itemId: 11000001}, {itemId: 11100002}]}];
                    r.ret = ler(qual);
                    break;
                case 199447:
                    if (!arvore.madura) throw new Error("verde");
                    r.ret = mudar(qual, "colhe:" + p.awardIdx, function():void { arvore.madura = 0; arvore.agua = 1; });
                    break;
                case 199446:
                    if (!arvore.agua) throw new Error("já regada");
                    r.ret = mudar(qual, "rega", function():void { arvore.agua = 0; });
                    break;
                case 199443: r.canOneKeyWater = arvore.devolver; r.ret = ler(qual); break;
                case 199441: r.ret = mudar(qual, "devolve", function():void { arvore.devolver = 0; }); break;
                case 260870: r.storeInfo = {itemList: loja}; r.retInfo = ler(qual); break;
                case 260871:
                    for each (var i:Object in loja) if (i.itemId == p.itemId) var quer:Object = i;
                    if (p.num != 1 || quer.sellFlag || quer.needItemId != 11000001) throw new Error("compra errada");
                    r.retInfo = mudar(qual, "compra:" + p.itemId, function():void { quer.sellFlag = 1; ganhar(-quer.needItemNum); });
                    // A do 4 vem sem a loja.
                    if (p.itemId != 4) r.storeInfo = {itemList: loja};
                    break;
                case 261921:
                    for each (var b:Object in baus) if (b.id == p.id) var bau:Object = b;
                    if (bau.exchangeCount || bau.needPoint > atividade.activePoint) throw new Error("baú errado");
                    r.retInfo = mudar(qual, "bau:" + p.id, function():void { bau.exchangeCount = 1; });
                    break;
                default: throw new Error("mensagem proibida " + qual);
            }
        }
        private static function acabar(comando:Command, ret:Object):void {
            if (ret == null) return;
            comando.ecode = ret.code;
            comando.finish();
        }
        public static function enviarAmigo(comando:Command, indice:int, nome:String, quem:ProtoPlayerKey):void {
            for each (var outra:Object in missoes) if (outra.friendId && outra.friendId.uin == quem.uin) throw new Error("amigo ocupado");
            if (missoes[indice].taskStatus != 0 || nome != "Amigo " + quem.uin || quem.svrId != 5) throw new Error("envio errado");
            acabar(comando, mudar(199426, "envia:" + indice + ":" + quem.uin, function():void { missoes[indice] = {taskStatus: 1, friendId: quem}; }));
        }
        public static function regarAmigo(comando:Object, quem:ProtoPlayerKey):void {
            for each (var a:Object in amigos) if (a.friendKey.uin == quem.uin) var ele:Object = a;
            if (!ele.canWatering || arvore.ajudas <= 0) throw new Error("não pode regar");
            var ret:Object = mudar(199440, "rega:" + quem.uin, function():void { ele.canWatering = 0; arvore.ajudas--; });
            if (ret == null) return;
            comando.status = ret.code;
            comando.result = {myWishTreeState: {leftHelpNum: arvore.ajudas}};
            comando.finish();
        }
        public static function verAtividade(comando:Command):void {
            atividade = {activePoint: 60, dailyItemStore: {items: baus}};
            acabar(comando, ler(251138));
        }
        public static function irParaCasa():void {
            feitos.push("casa");
            if (estraga[26] == "cala") return;
            cena.sceneToId = 9;
            depois.push(function():void {}, function():void { cena.sceneId = 9; }, function():void { casa.ninjaData = {ninjaList: ninjas}; });
        }
    }
}

package task.commands {
    import com.tencent.morefun.framework.base.*;
    public class HrefEventCommand extends Command {
        private var para:String;
        public function HrefEventCommand(para:String) { this.para = para; }
        override public function call():void { if (para != "gotoHome") throw new Error("lugar errado"); Rotina.irParaCasa(); }
    }
}
package hud.command {
    import com.tencent.morefun.framework.base.*;
    public class RequestActivityHubItemDataCommand extends Command {
        override public function call():void { var eu:Command = this; Rotina.depois.push(function():void { Rotina.verAtividade(eu); }); }
    }
}
package com.tencent.morefun.naruto.plugin.home.command {
    import com.tencent.morefun.framework.base.*;
    import serverProto.inc.ProtoPlayerKey;
    public class RequestDispatchFriendCommand extends Command {
        private var indice:int, nome:String, quem:ProtoPlayerKey;
        public function RequestDispatchFriendCommand(indice:int, nome:String, quem:ProtoPlayerKey) { this.indice = indice; this.nome = nome; this.quem = quem; }
        override public function call():void { var eu:Command = this; Rotina.depois.push(function():void { Rotina.enviarAmigo(eu, indice, nome, quem); }); }
    }
}
package com.tencent.morefun.naruto.plugin.home.command {
    import com.tencent.morefun.framework.base.*;
    import serverProto.inc.ProtoPlayerKey;
    public class HelpWaterWishTreeProtoCommand extends Command {
        public var friend_id:ProtoPlayerKey;
        public var status:int;
        public var result:Object;
        override public function call():void { var eu:Object = this; Rotina.depois.push(function():void { Rotina.regarAmigo(eu, friend_id); }); }
    }
}
package com.tencent.morefun.framework.base {
    public class AmigosNoBanho {
        private var mPlayerList:Array;
        public function chegaram():void { mPlayerList = [{}, {}, {}]; }
        public function AI__helpFriendBath():Boolean {
            var banho:Object = Rotina.casa.bathData;
            if (!mPlayerList || banho.restHelpBathTimes <= 0) return false;
            Rotina.depois.push(function():void {}, function():void { Rotina.mudar(1, "ensaboa", function():void { banho.restHelpBathTimes--; }); });
            return true;
        }
    }
}
package com.tencent.morefun.framework.base {
    public class TelaDasFontes {
        private var mFriendPanel:AmigosNoBanho = new AmigosNoBanho();
        private var leu:Boolean;
        public function TelaDasFontes() { Rotina.depois.push(function():void {}, function():void { leu = true; }); }
        public function AI__getInfoCommandIsFinish():Boolean { return leu; }
        public function AI__clickTakeBathButton():Boolean {
            if (Rotina.estraga[2] == "recusa") return false;
            Rotina.depois.push(function():void { Rotina.mudar(2, "banho", function():void { Rotina.casa.bathData.isBathing = true; }); },
                function():void {}, function():void {}, function():void { mFriendPanel.chegaram(); });
            return true;
        }
        public function AI__helpFriendBath():Boolean { return mFriendPanel.AI__helpFriendBath(); }
    }
}
package home.cmd {
    import com.tencent.morefun.framework.base.*;
    public class OpenSpringBathCommand extends Command {
        override public function call():void { Rotina.depois.push(function():void { Rotina.aberta = new TelaDasFontes(); }); }
    }
}
package com.tencent.morefun.naruto.plugin.ui.box {
    import com.tencent.morefun.framework.base.Rotina;
    public class BoxManager {
        public static function getBoxByName(nome:String):Object { return nome == "SpringBathPanel" ? Rotina.aberta : null; }
        public static function hideBoxByName(nome:String):void { if (nome == "SpringBathPanel") { Rotina.aberta = null; Rotina.feitos.push("fecha-fontes"); } }
    }
}

package {
    import flash.display.MovieClip;
    import flash.events.Event;
    import base.ApplicationData;
    import com.tencent.morefun.framework.base.Servidor;
    import com.tencent.morefun.framework.base.Talentos;
    import com.tencent.morefun.framework.base.Resto;
    import com.tencent.morefun.framework.base.Rotina;
    import com.tencent.morefun.naruto.plugin.majorRole.commands.RequestSetTalentCommand;
    import base.ProtocalUtil;
    import majorRole.datas.TalentData;
    import majorRole.model.TalentSkillManager;
    import ninja.command.OperateFormationCommand;
    import ninja.command.RequestFormationCommand;
    import ninja.command.RequestFormationTroopCommand;
    import ninja.command.RequestNinjaDetailCommand;

    public class Principal extends MovieClip {
        private static var usadas:Array = [OperateFormationCommand, RequestFormationCommand, RequestFormationTroopCommand, RequestNinjaDetailCommand, RequestSetTalentCommand, ProtocalUtil, TalentData, TalentSkillManager];
        public function Principal() { addEventListener(Event.ENTER_FRAME, function(_:Event):void { Servidor.atender(); Talentos.atender(); Resto.atender(); Rotina.atender(); }); }
        public static function registro(_:int):String { return Servidor.registro(); }
        public static function recusar(vez:int):String { Servidor.recusa = vez; return ""; }
        public static function travar(vez:int):String { Servidor.trava = vez; return ""; }
        public static function perder(vez:int):String { Servidor.perde = vez; return ""; }
        public static function calar(quantos:int):String { Servidor.limite = quantos; return ""; }
        public static function tema(id:int):String { ApplicationData.tema.arena_theme_info = {arenaThemeId: id}; return ""; }
        public static function talentos(_:int):String {
            return Talentos.feitos.join(" ") + " | " + Talentos.paginas[1].join("") + " " + Talentos.paginas[19].join("");
        }
        public static function modo(qual:int):String { Talentos.modo = qual; return ""; }
        public static function resto(_:int):String { return Resto.registro(); }
        // A etapa vezes dez mais o que dá errado nela: veja `Resto.falha`.
        public static function falhar(qual:int):String { Resto.falha[int(qual / 10)] = qual % 10; return ""; }
        public static function ouvintes(_:int):String { return "" + ProtocalUtil.instance.ouvintes(); }
        public static function rotina(_:int):String { return Rotina.feitos.join(" "); }
        // O que dá errado na mensagem: veja `Rotina.estraga`.
        public static function estragar(como:String, qual:int):String { Rotina.estraga[qual] = como; return ""; }
        public static function parado(_:int):String { Rotina.parar(); return ""; }
        public static function naEquipe(_:int):String { Rotina.equipe.isJoined = true; return ""; }
        public static function moedas(_:int):String { return "" + ApplicationData.singleton.selfInfo.money; }
        public static function esvaziar(_:int):String { Servidor.casas = {}; return ""; }
        public static function inverter(_:int):String { Servidor.sinal = -1; return ""; }
    }
}
